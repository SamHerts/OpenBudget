use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::config::AppConfig;
use crate::db::models::{
    Account, BalanceSnapshot, DocumentRecord, InvestmentHolding, InvestmentProjectionSettings,
    InvestmentStatement, Paystub,
};
use crate::error::{AppError, AppResult};
use crate::parsers::pdf::{classify_holding_asset_class, extract_pdf_layout_text, parse_pdf_text};
use crate::parsers::StagedInvestmentStatement;

pub fn is_investment_account_type(account_type: &str) -> bool {
    matches!(account_type, "investment" | "retirement" | "hsa")
}

pub fn infer_tax_bucket(account_type: &str, account_name: &str) -> &'static str {
    match account_type {
        "hsa" => "hsa",
        "investment" => "taxable",
        "retirement" => {
            if account_name.to_lowercase().contains("roth") {
                "tax_free_roth"
            } else {
                "tax_deferred"
            }
        }
        _ => "taxable",
    }
}

pub fn asset_class_meta(key: &str) -> (&'static str, &'static str) {
    match key {
        "us_equity" => ("US Equities", "#6366f1"),
        "intl_equity" => ("International Equities", "#0ea5e9"),
        "fixed_income" => ("Fixed Income / Bonds", "#10b981"),
        "real_estate" => ("Real Estate (REITs)", "#f59e0b"),
        "commodities" => ("Commodities & Gold", "#eab308"),
        "cash" => ("Cash & Stable Value", "#14b8a6"),
        "unitemized" => ("Unitemized Accounts", "#64748b"),
        _ => ("Other", "#a855f7"),
    }
}

pub fn tax_bucket_meta(key: &str) -> (&'static str, &'static str) {
    match key {
        "tax_free_roth" => ("Tax-Free (Roth)", "#10b981"),
        "tax_deferred" => ("Tax-Deferred (401k / Trad IRA)", "#6366f1"),
        "taxable" => ("Taxable Brokerage", "#0ea5e9"),
        "hsa" => ("HSA (Triple Tax-Advantaged)", "#f59e0b"),
        _ => ("Other", "#94a3b8"),
    }
}

/// Modified Dietz period return %: `gain / (beginning + 0.5 * net_flows) * 100`.
pub fn modified_dietz_return_pct(
    beginning_cents: i64,
    net_flows_cents: i64,
    gain_cents: i64,
) -> Option<f64> {
    if beginning_cents <= 0 {
        return None;
    }
    let avg_capital = beginning_cents as f64 + 0.5 * (net_flows_cents as f64);
    if avg_capital <= 100.0 {
        return None;
    }
    Some((gain_cents as f64 / avg_capital) * 100.0)
}

/// Shared transactional upsert for an investment statement and its holdings.
pub async fn upsert_investment_statement_tx(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    account_id: &str,
    document_id: Option<&str>,
    stmt: &StagedInvestmentStatement,
    notes: &str,
) -> AppResult<(String, usize)> {
    if crate::date_util::normalize_iso_date(&stmt.statement_date).as_deref()
        != Some(stmt.statement_date.as_str())
    {
        return Err(AppError::BadRequest(format!(
            "Invalid investment statement_date '{}'. Expected YYYY-MM-DD.",
            stmt.statement_date
        )));
    }
    let existing: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM investment_statements WHERE account_id = ?1 AND statement_date = ?2",
    )
    .bind(account_id)
    .bind(&stmt.statement_date)
    .fetch_optional(&mut **tx_db)
    .await?;

    let stmt_id = existing
        .map(|r| r.0)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    sqlx::query(
        r#"
        INSERT INTO investment_statements (
            id, account_id, statement_date, period_start,
            beginning_balance_cents, ending_balance_cents, cash_balance_cents, securities_value_cents,
            employee_contributions_cents, employer_contributions_cents,
            ytd_employee_contributions_cents, ytd_employer_contributions_cents,
            dividends_cents, ytd_dividends_cents, fees_cents, net_transfers_cents,
            gain_loss_cents, ytd_gain_loss_cents,
            vested_balance_cents, prior_year_end_value_cents, estimated_annual_income_cents,
            document_id, notes
        )
        VALUES (
            ?1, ?2, ?3, ?4,
            ?5, ?6, ?7, ?8,
            ?9, ?10,
            ?11, ?12,
            ?13, ?14, ?15, ?16,
            ?17, ?18,
            ?19, ?20, ?21,
            ?22, ?23
        )
        ON CONFLICT(account_id, statement_date) DO UPDATE SET
            period_start = COALESCE(excluded.period_start, investment_statements.period_start),
            beginning_balance_cents = excluded.beginning_balance_cents,
            ending_balance_cents = excluded.ending_balance_cents,
            cash_balance_cents = excluded.cash_balance_cents,
            securities_value_cents = excluded.securities_value_cents,
            employee_contributions_cents = excluded.employee_contributions_cents,
            employer_contributions_cents = excluded.employer_contributions_cents,
            ytd_employee_contributions_cents = excluded.ytd_employee_contributions_cents,
            ytd_employer_contributions_cents = excluded.ytd_employer_contributions_cents,
            dividends_cents = excluded.dividends_cents,
            ytd_dividends_cents = excluded.ytd_dividends_cents,
            fees_cents = excluded.fees_cents,
            net_transfers_cents = excluded.net_transfers_cents,
            gain_loss_cents = excluded.gain_loss_cents,
            ytd_gain_loss_cents = excluded.ytd_gain_loss_cents,
            vested_balance_cents = excluded.vested_balance_cents,
            prior_year_end_value_cents = excluded.prior_year_end_value_cents,
            estimated_annual_income_cents = excluded.estimated_annual_income_cents,
            document_id = COALESCE(excluded.document_id, investment_statements.document_id),
            notes = CASE WHEN excluded.notes <> '' THEN excluded.notes ELSE investment_statements.notes END
        "#,
    )
    .bind(&stmt_id)
    .bind(account_id)
    .bind(&stmt.statement_date)
    .bind(&stmt.period_start)
    .bind(stmt.beginning_balance_cents)
    .bind(stmt.ending_balance_cents)
    .bind(stmt.cash_balance_cents)
    .bind(stmt.securities_value_cents)
    .bind(stmt.employee_contributions_cents)
    .bind(stmt.employer_contributions_cents)
    .bind(stmt.ytd_employee_contributions_cents)
    .bind(stmt.ytd_employer_contributions_cents)
    .bind(stmt.dividends_cents)
    .bind(stmt.ytd_dividends_cents)
    .bind(stmt.fees_cents)
    .bind(stmt.net_transfers_cents)
    .bind(stmt.gain_loss_cents)
    .bind(stmt.ytd_gain_loss_cents)
    .bind(stmt.vested_balance_cents)
    .bind(stmt.prior_year_end_value_cents)
    .bind(stmt.estimated_annual_income_cents)
    .bind(document_id)
    .bind(notes)
    .execute(&mut **tx_db)
    .await?;

    // Replace holdings belonging to this statement so re-syncing is 100% idempotent
    sqlx::query("DELETE FROM investment_holdings WHERE statement_id = ?1")
        .bind(&stmt_id)
        .execute(&mut **tx_db)
        .await?;

    let mut inserted_holdings = 0usize;
    for h in &stmt.holdings {
        let asset_class = if matches!(
            h.asset_class.as_str(),
            "us_equity"
                | "intl_equity"
                | "fixed_income"
                | "real_estate"
                | "commodities"
                | "cash"
                | "other"
        ) {
            h.asset_class.as_str()
        } else {
            classify_holding_asset_class(&h.symbol, &h.name, None)
        };

        sqlx::query(
            r#"
            INSERT INTO investment_holdings (
                id, account_id, statement_id, as_of_date, symbol, name, asset_class,
                quantity, price_cents, market_value_cents, cost_basis_cents,
                unrealized_gain_cents, prior_market_value_cents, est_annual_income_cents,
                yield_bps, weight_bps
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(account_id)
        .bind(&stmt_id)
        .bind(&stmt.statement_date)
        .bind(h.symbol.trim().to_uppercase())
        .bind(h.name.trim())
        .bind(asset_class)
        .bind(h.quantity)
        .bind(h.price_cents)
        .bind(h.market_value_cents)
        .bind(h.cost_basis_cents)
        .bind(h.unrealized_gain_cents)
        .bind(h.prior_market_value_cents)
        .bind(h.est_annual_income_cents)
        .bind(h.yield_bps)
        .bind(h.weight_bps)
        .execute(&mut **tx_db)
        .await?;
        inserted_holdings += 1;
    }

    Ok((stmt_id, inserted_holdings))
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncInvestmentDocsResult {
    pub documents_scanned: usize,
    pub statements_synced: usize,
    pub holdings_synced: usize,
}

/// Deterministically re-parse committed investment/retirement statement documents and upsert
/// their performance metrics and holdings into SQLite.
pub async fn sync_investment_documents(
    pool: &SqlitePool,
    config: Option<&AppConfig>,
) -> AppResult<SyncInvestmentDocsResult> {
    let docs = sqlx::query_as::<_, DocumentRecord>(
        r#"
        SELECT d.*
        FROM documents d
        JOIN accounts a ON a.id = d.account_id
        WHERE d.status = 'committed'
          AND (
              d.document_kind = 'balance_statement'
              OR a.account_type IN ('investment', 'retirement', 'hsa')
          )
        ORDER BY COALESCE(d.statement_date, d.created_at) ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut statements_synced = 0usize;
    let mut holdings_synced = 0usize;
    let documents_scanned = docs.len();

    let mut tx_db = pool.begin().await?;

    for doc in docs {
        let Some(ref acct_id) = doc.account_id else {
            continue;
        };

        let text = if let Some(ref existing) = doc.extracted_text
            && !existing.trim().is_empty()
        {
            existing.clone()
        } else if let Some(cfg) = config {
            let abs_path = cfg.archive_dir().join(&doc.stored_path);
            if abs_path.exists() && doc.mime_type == "application/pdf" {
                match tokio::task::spawn_blocking(move || extract_pdf_layout_text(&abs_path)).await {
                    Ok(Ok(t)) => t,
                    _ => continue,
                }
            } else {
                continue;
            }
        } else {
            continue;
        };

        let parsed = parse_pdf_text(&text, &doc.original_filename, &[], Some("balance_statement"));
        if let Some(ref inv_stmt) = parsed.investment_statement {
            let note = format!("Synced from {}", doc.original_filename);
            let (_, h_count) =
                upsert_investment_statement_tx(&mut tx_db, acct_id, Some(&doc.id), inv_stmt, &note)
                    .await?;
            statements_synced += 1;
            holdings_synced += h_count;
        }
    }

    sqlx::query(
        r#"
        INSERT INTO app_settings (key, value, updated_at)
        VALUES ('investments_initial_backfill_done', '1', datetime('now'))
        ON CONFLICT(key) DO UPDATE SET value = '1', updated_at = datetime('now')
        "#,
    )
    .execute(&mut *tx_db)
    .await?;

    tx_db.commit().await?;

    Ok(SyncInvestmentDocsResult {
        documents_scanned,
        statements_synced,
        holdings_synced,
    })
}

/// Runs a safe one-time automatic backfill if the user has already committed investment
/// PDF statements before this feature was installed.
pub async fn ensure_initial_backfill(
    pool: &SqlitePool,
    config: Option<&AppConfig>,
) -> AppResult<()> {
    let done: Option<(String,)> = sqlx::query_as(
        "SELECT value FROM app_settings WHERE key = 'investments_initial_backfill_done'",
    )
    .fetch_optional(pool)
    .await?;
    if done.as_ref().is_some_and(|v| v.0 == "1") {
        return Ok(());
    }

    let (stmt_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM investment_statements")
        .fetch_one(pool)
        .await?;
    if stmt_count > 0 {
        sqlx::query(
            r#"
            INSERT INTO app_settings (key, value, updated_at)
            VALUES ('investments_initial_backfill_done', '1', datetime('now'))
            ON CONFLICT(key) DO UPDATE SET value = '1', updated_at = datetime('now')
            "#,
        )
        .execute(pool)
        .await?;
        return Ok(());
    }

    let (candidate_docs,): (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(*)
        FROM documents d
        JOIN accounts a ON a.id = d.account_id
        WHERE d.status = 'committed'
          AND d.extracted_text IS NOT NULL
          AND (
              d.document_kind = 'balance_statement'
              OR a.account_type IN ('investment', 'retirement', 'hsa')
          )
        "#,
    )
    .fetch_one(pool)
    .await?;

    if candidate_docs > 0 {
        sync_investment_documents(pool, config).await?;
    }

    Ok(())
}

// ============================================================================
// Response View Models
// ============================================================================

#[derive(Debug, Clone, Serialize)]
pub struct PortfolioSummaryKpis {
    pub total_value_cents: i64,
    pub brokerage_value_cents: i64,
    pub retirement_value_cents: i64,
    pub hsa_value_cents: i64,
    pub total_cash_cents: i64,
    pub total_securities_cents: i64,
    pub total_vested_cents: i64,
    pub unvested_cents: i64,
    pub total_cost_basis_cents: i64,
    pub total_unrealized_gain_cents: i64,
    pub total_unrealized_gain_pct: Option<f64>,
    pub cost_basis_coverage_value_cents: i64,
    pub ytd_year: i32,
    pub ytd_employee_contributions_cents: i64,
    pub ytd_employer_contributions_cents: i64,
    pub ytd_dividends_cents: i64,
    pub ytd_gain_loss_cents: i64,
    pub est_annual_dividend_income_cents: i64,
    pub portfolio_yield_pct: Option<f64>,
    pub latest_period_change_cents: i64,
    pub latest_period_return_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvestmentStatementView {
    #[serde(flatten)]
    pub statement: InvestmentStatement,
    pub account_name: String,
    pub account_type: String,
    pub tax_bucket: String,
    pub document_filename: Option<String>,
    pub holdings_count: usize,
    pub period_return_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvestmentAccountSummary {
    pub account: Account,
    pub tax_bucket: String,
    pub tax_bucket_label: String,
    pub latest_statement: Option<InvestmentStatement>,
    pub latest_document_id: Option<String>,
    pub statement_count: usize,
    pub holdings_count: usize,
    pub cash_balance_cents: i64,
    pub securities_value_cents: i64,
    pub cost_basis_cents: Option<i64>,
    pub unrealized_gain_cents: Option<i64>,
    pub unrealized_gain_pct: Option<f64>,
    pub ytd_employee_contributions_cents: i64,
    pub ytd_employer_contributions_cents: i64,
    pub ytd_dividends_cents: i64,
    pub ytd_gain_loss_cents: i64,
    pub ytd_return_pct: Option<f64>,
    pub latest_period_return_pct: Option<f64>,
    pub est_annual_income_cents: i64,
    pub vested_balance_cents: Option<i64>,
    pub share_of_portfolio_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvestmentHoldingView {
    #[serde(flatten)]
    pub holding: InvestmentHolding,
    pub account_name: String,
    pub account_type: String,
    pub tax_bucket: String,
    pub asset_class_label: String,
    pub portfolio_weight_pct: f64,
    pub unrealized_gain_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HoldingAccountSlice {
    pub account_id: String,
    pub account_name: String,
    pub tax_bucket: String,
    pub quantity: f64,
    pub market_value_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AggregatedHolding {
    pub symbol: String,
    pub name: String,
    pub asset_class: String,
    pub asset_class_label: String,
    pub total_quantity: f64,
    pub weighted_price_cents: i64,
    pub total_market_value_cents: i64,
    pub total_cost_basis_cents: Option<i64>,
    pub total_unrealized_gain_cents: Option<i64>,
    pub unrealized_gain_pct: Option<f64>,
    pub total_est_annual_income_cents: i64,
    pub effective_yield_pct: Option<f64>,
    pub portfolio_weight_pct: f64,
    pub accounts: Vec<HoldingAccountSlice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AllocationBucket {
    pub key: String,
    pub label: String,
    pub color: String,
    pub value_cents: i64,
    pub pct: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvestmentPerformancePoint {
    pub month: String,
    pub total_value_cents: i64,
    pub brokerage_cents: i64,
    pub retirement_cents: i64,
    pub hsa_cents: i64,
    pub period_contributions_cents: i64,
    pub period_employer_match_cents: i64,
    pub period_dividends_cents: i64,
    pub period_fees_cents: i64,
    pub period_gain_loss_cents: i64,
    pub by_account: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectedContributionDefaults {
    pub annual_gross_salary_cents: i64,
    pub monthly_401k_employee_cents: i64,
    pub monthly_401k_employer_match_cents: i64,
    pub implied_employee_401k_bps: i64,
    pub implied_employer_match_rate_bps: i64,
    pub monthly_ira_cents: i64,
    pub monthly_hsa_cents: i64,
    pub monthly_brokerage_cents: i64,
    pub paystub_count_used: usize,
    pub source_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectionSettingsPayload {
    pub current_age: i64,
    pub retirement_age: i64,
    pub annual_salary_cents: i64,
    pub salary_growth_bps: i64,
    pub expected_return_bps: i64,
    pub inflation_bps: i64,
    pub safe_withdrawal_bps: i64,
    pub employee_401k_mode: String,
    pub employee_401k_bps: i64,
    pub employee_401k_monthly_cents: i64,
    pub employer_match_mode: String,
    pub employer_match_rate_bps: i64,
    pub employer_match_cap_bps: i64,
    pub employer_base_bps: i64,
    pub employer_match_monthly_cents: i64,
    pub ira_monthly_cents: i64,
    pub brokerage_monthly_cents: i64,
    pub hsa_monthly_cents: i64,
    pub extra_monthly_cents: i64,
    pub annual_lump_sum_cents: i64,
    pub enforce_irs_401k_cap: bool,
    pub included_account_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvestmentsOverviewResponse {
    pub summary: PortfolioSummaryKpis,
    pub accounts: Vec<InvestmentAccountSummary>,
    pub performance_history: Vec<InvestmentPerformancePoint>,
    pub holdings: Vec<InvestmentHoldingView>,
    pub aggregated_holdings: Vec<AggregatedHolding>,
    pub asset_allocation: Vec<AllocationBucket>,
    pub tax_bucket_allocation: Vec<AllocationBucket>,
    pub statements: Vec<InvestmentStatementView>,
    pub detected_defaults: DetectedContributionDefaults,
    pub projection_settings: ProjectionSettingsPayload,
    pub unparsed_statement_docs: usize,
}

fn estimate_period_months(period_start: Option<&str>, statement_date: &str) -> f64 {
    let Some(start_s) = period_start else {
        return 1.0;
    };
    let (Ok(s), Ok(e)) = (
        NaiveDate::parse_from_str(start_s, "%Y-%m-%d"),
        NaiveDate::parse_from_str(statement_date, "%Y-%m-%d"),
    ) else {
        return 1.0;
    };
    let days = (e - s).num_days().max(1) as f64;
    (days / 30.4375).round().clamp(1.0, 12.0)
}

fn elapsed_months_in_year(date_str: &str) -> f64 {
    date_str
        .get(5..7)
        .and_then(|m| m.parse::<f64>().ok())
        .unwrap_or(12.0)
        .clamp(1.0, 12.0)
}

fn detect_contribution_defaults(
    paystubs: &[Paystub],
    statements: &[InvestmentStatement],
    accounts: &[Account],
) -> DetectedContributionDefaults {
    // 1. Estimate pay frequency and gross salary / 401k / HSA from recent paystubs
    let mut annual_gross_salary_cents: i64 = 0;
    let mut monthly_401k_from_paystubs: i64 = 0;
    let mut monthly_match_from_paystubs: i64 = 0;
    let mut monthly_hsa_cents: i64 = 0;
    let mut paystub_count_used = 0usize;

    if !paystubs.is_empty() {
        let recent: Vec<&Paystub> = paystubs.iter().take(12).collect();
        paystub_count_used = recent.len();

        // Median day gap between consecutive paystubs -> paychecks per year
        let mut gaps: Vec<i64> = Vec::new();
        for win in recent.windows(2) {
            if let (Ok(d1), Ok(d2)) = (
                NaiveDate::parse_from_str(&win[0].pay_date, "%Y-%m-%d"),
                NaiveDate::parse_from_str(&win[1].pay_date, "%Y-%m-%d"),
            ) {
                let diff = (d1 - d2).num_days().abs();
                if diff > 0 {
                    gaps.push(diff);
                }
            }
        }
        gaps.sort_unstable();
        let median_gap = gaps.get(gaps.len() / 2).copied().unwrap_or(30);
        let paychecks_per_year: f64 = if median_gap <= 9 {
            52.0
        } else if median_gap <= 15 {
            26.0
        } else if median_gap <= 20 {
            24.0
        } else {
            12.0
        };

        let sample_n = recent.len().min(6);
        let recent_sample = &recent[..sample_n];

        // Use most recent 3 non-zero gross paystubs so raises are reflected immediately
        let gross_vals: Vec<i64> = recent_sample
            .iter()
            .filter(|p| p.gross_pay_cents > 0)
            .take(3)
            .map(|p| p.gross_pay_cents)
            .collect();
        if !gross_vals.is_empty() {
            let avg_gross = gross_vals.iter().sum::<i64>() as f64 / gross_vals.len() as f64;
            annual_gross_salary_cents = (avg_gross * paychecks_per_year).round() as i64;
        }

        let k401_vals: Vec<i64> = recent_sample
            .iter()
            .filter(|p| p.retirement_401k_cents > 0)
            .take(4)
            .map(|p| p.retirement_401k_cents)
            .collect();
        if !k401_vals.is_empty() {
            let avg_401k = k401_vals.iter().sum::<i64>() as f64 / k401_vals.len() as f64;
            monthly_401k_from_paystubs = (avg_401k * paychecks_per_year / 12.0).round() as i64;
        }

        let match_vals: Vec<i64> = recent_sample
            .iter()
            .filter(|p| p.employer_match_cents > 0)
            .take(4)
            .map(|p| p.employer_match_cents)
            .collect();
        if !match_vals.is_empty() {
            let avg_m = match_vals.iter().sum::<i64>() as f64 / match_vals.len() as f64;
            monthly_match_from_paystubs = (avg_m * paychecks_per_year / 12.0).round() as i64;
        }

        let hsa_vals: Vec<i64> = recent_sample
            .iter()
            .filter(|p| p.hsa_cents > 0)
            .take(4)
            .map(|p| p.hsa_cents)
            .collect();
        if !hsa_vals.is_empty() {
            let avg_h = hsa_vals.iter().sum::<i64>() as f64 / hsa_vals.len() as f64;
            monthly_hsa_cents = (avg_h * paychecks_per_year / 12.0).round() as i64;
        }
    }

    // 2. Supplement 401(k) employee/employer match & IRA contributions from investment statements
    let acct_map: HashMap<&str, &Account> = accounts.iter().map(|a| (a.id.as_str(), a)).collect();

    let mut monthly_401k_from_stmt: i64 = 0;
    let mut monthly_match_from_stmt: i64 = 0;
    let mut monthly_ira_cents: i64 = 0;

    // Statements are ordered statement_date DESC, so first match per account is latest
    let mut seen_accts: BTreeSet<&str> = BTreeSet::new();
    for s in statements {
        if !seen_accts.insert(s.account_id.as_str()) {
            continue;
        }
        let Some(acct) = acct_map.get(s.account_id.as_str()) else {
            continue;
        };
        let name_l = acct.name.to_lowercase();
        let period_mos = estimate_period_months(s.period_start.as_deref(), &s.statement_date);
        let ytd_mos = elapsed_months_in_year(&s.statement_date);

        if name_l.contains("401") || name_l.contains("403") || name_l.contains("457") || s.employer_contributions_cents > 0 || s.ytd_employer_contributions_cents > 0 {
            if s.employee_contributions_cents > 0 {
                monthly_401k_from_stmt +=
                    (s.employee_contributions_cents as f64 / period_mos).round() as i64;
            } else if s.ytd_employee_contributions_cents > 0 {
                monthly_401k_from_stmt +=
                    (s.ytd_employee_contributions_cents as f64 / ytd_mos).round() as i64;
            }
            if s.employer_contributions_cents > 0 {
                monthly_match_from_stmt +=
                    (s.employer_contributions_cents as f64 / period_mos).round() as i64;
            } else if s.ytd_employer_contributions_cents > 0 {
                monthly_match_from_stmt +=
                    (s.ytd_employer_contributions_cents as f64 / ytd_mos).round() as i64;
            }
        } else if name_l.contains("ira") {
            if s.ytd_employee_contributions_cents > 0 {
                monthly_ira_cents +=
                    (s.ytd_employee_contributions_cents as f64 / ytd_mos).round() as i64;
            } else if s.employee_contributions_cents > 0 {
                monthly_ira_cents +=
                    (s.employee_contributions_cents as f64 / period_mos).round() as i64;
            }
        }
    }

    let monthly_401k_employee_cents = if monthly_401k_from_stmt > 0 {
        monthly_401k_from_stmt
    } else {
        monthly_401k_from_paystubs
    };
    let monthly_401k_employer_match_cents = if monthly_match_from_stmt > 0 {
        monthly_match_from_stmt
    } else {
        monthly_match_from_paystubs
    };

    let implied_employee_401k_bps = if annual_gross_salary_cents > 0 && monthly_401k_employee_cents > 0
    {
        (((monthly_401k_employee_cents * 12) as f64 / annual_gross_salary_cents as f64) * 10_000.0)
            .round() as i64
    } else {
        300 // 3.0% sensible fallback
    };

    let implied_employer_match_rate_bps =
        if monthly_401k_employee_cents > 0 && monthly_401k_employer_match_cents > 0 {
            ((monthly_401k_employer_match_cents as f64 / monthly_401k_employee_cents as f64)
                * 10_000.0)
                .round() as i64
        } else {
            5000 // 50% sensible fallback
        };

    let mut sources = Vec::new();
    if paystub_count_used > 0 {
        sources.push(format!("{paystub_count_used} recent paystubs"));
    }
    if monthly_401k_from_stmt > 0 || monthly_match_from_stmt > 0 || monthly_ira_cents > 0 {
        sources.push("investment statements".to_string());
    }
    let source_note = if sources.is_empty() {
        "Default assumptions (customize below to match your plan)".to_string()
    } else {
        format!("Auto-detected from {}", sources.join(" & "))
    };

    DetectedContributionDefaults {
        annual_gross_salary_cents,
        monthly_401k_employee_cents,
        monthly_401k_employer_match_cents,
        implied_employee_401k_bps,
        implied_employer_match_rate_bps,
        monthly_ira_cents,
        monthly_hsa_cents,
        monthly_brokerage_cents: 0,
        paystub_count_used,
        source_note,
    }
}

fn default_projection_settings(
    defaults: &DetectedContributionDefaults,
    accounts: &[Account],
) -> ProjectionSettingsPayload {
    let has_salary = defaults.annual_gross_salary_cents > 0;
    let emp_bps = if has_salary && defaults.monthly_401k_employee_cents > 0 {
        defaults.implied_employee_401k_bps.clamp(0, 5000)
    } else {
        600
    };
    let match_rate_bps = if defaults.monthly_401k_employer_match_cents > 0 {
        // Snap near clean common percentages (e.g. 49.98% -> 50.00%, 100.01% -> 100.00%)
        let raw = defaults.implied_employer_match_rate_bps.clamp(0, 20_000);
        if (raw - 5000).abs() <= 100 {
            5000
        } else if (raw - 10_000).abs() <= 100 {
            10_000
        } else {
            raw
        }
    } else {
        5000
    };
    let match_cap_bps = emp_bps.max(600);

    ProjectionSettingsPayload {
        current_age: 32,
        retirement_age: 65,
        annual_salary_cents: defaults.annual_gross_salary_cents,
        salary_growth_bps: 300,
        expected_return_bps: 750,
        inflation_bps: 250,
        safe_withdrawal_bps: 400,
        employee_401k_mode: if has_salary {
            "percent".to_string()
        } else {
            "fixed_monthly".to_string()
        },
        employee_401k_bps: emp_bps,
        employee_401k_monthly_cents: defaults.monthly_401k_employee_cents,
        employer_match_mode: if has_salary {
            "formula".to_string()
        } else {
            "fixed_monthly".to_string()
        },
        employer_match_rate_bps: match_rate_bps,
        employer_match_cap_bps: match_cap_bps,
        employer_base_bps: 0,
        employer_match_monthly_cents: defaults.monthly_401k_employer_match_cents,
        ira_monthly_cents: defaults.monthly_ira_cents,
        brokerage_monthly_cents: defaults.monthly_brokerage_cents,
        hsa_monthly_cents: defaults.monthly_hsa_cents,
        extra_monthly_cents: 0,
        annual_lump_sum_cents: 0,
        enforce_irs_401k_cap: true,
        included_account_ids: accounts.iter().map(|a| a.id.clone()).collect(),
    }
}

fn projection_row_to_payload(
    row: InvestmentProjectionSettings,
    accounts: &[Account],
) -> ProjectionSettingsPayload {
    let mut included: Vec<String> =
        serde_json::from_str(&row.included_account_ids_json).unwrap_or_default();
    if included.is_empty() {
        included = accounts.iter().map(|a| a.id.clone()).collect();
    }
    ProjectionSettingsPayload {
        current_age: row.current_age,
        retirement_age: row.retirement_age,
        annual_salary_cents: row.annual_salary_cents,
        salary_growth_bps: row.salary_growth_bps,
        expected_return_bps: row.expected_return_bps,
        inflation_bps: row.inflation_bps,
        safe_withdrawal_bps: row.safe_withdrawal_bps,
        employee_401k_mode: row.employee_401k_mode,
        employee_401k_bps: row.employee_401k_bps,
        employee_401k_monthly_cents: row.employee_401k_monthly_cents,
        employer_match_mode: row.employer_match_mode,
        employer_match_rate_bps: row.employer_match_rate_bps,
        employer_match_cap_bps: row.employer_match_cap_bps,
        employer_base_bps: row.employer_base_bps,
        employer_match_monthly_cents: row.employer_match_monthly_cents,
        ira_monthly_cents: row.ira_monthly_cents,
        brokerage_monthly_cents: row.brokerage_monthly_cents,
        hsa_monthly_cents: row.hsa_monthly_cents,
        extra_monthly_cents: row.extra_monthly_cents,
        annual_lump_sum_cents: row.annual_lump_sum_cents,
        enforce_irs_401k_cap: row.enforce_irs_401k_cap != 0,
        included_account_ids: included,
    }
}

pub async fn save_projection_settings(
    pool: &SqlitePool,
    req: &ProjectionSettingsPayload,
) -> AppResult<ProjectionSettingsPayload> {
    let emp_mode = if req.employee_401k_mode == "fixed_monthly" {
        "fixed_monthly"
    } else {
        "percent"
    };
    let match_mode = if req.employer_match_mode == "fixed_monthly" {
        "fixed_monthly"
    } else {
        "formula"
    };
    let current_age = req.current_age.clamp(16, 95);
    let retirement_age = req.retirement_age.clamp(current_age + 1, 100);
    let included_json =
        serde_json::to_string(&req.included_account_ids).unwrap_or_else(|_| "[]".to_string());

    sqlx::query(
        r#"
        INSERT INTO investment_projection_settings (
            id, current_age, retirement_age, annual_salary_cents, salary_growth_bps,
            expected_return_bps, inflation_bps, safe_withdrawal_bps,
            employee_401k_mode, employee_401k_bps, employee_401k_monthly_cents,
            employer_match_mode, employer_match_rate_bps, employer_match_cap_bps,
            employer_base_bps, employer_match_monthly_cents,
            ira_monthly_cents, brokerage_monthly_cents, hsa_monthly_cents,
            extra_monthly_cents, annual_lump_sum_cents, enforce_irs_401k_cap,
            included_account_ids_json, updated_at
        )
        VALUES (
            'default', ?1, ?2, ?3, ?4,
            ?5, ?6, ?7,
            ?8, ?9, ?10,
            ?11, ?12, ?13,
            ?14, ?15,
            ?16, ?17, ?18,
            ?19, ?20, ?21,
            ?22, datetime('now')
        )
        ON CONFLICT(id) DO UPDATE SET
            current_age = excluded.current_age,
            retirement_age = excluded.retirement_age,
            annual_salary_cents = excluded.annual_salary_cents,
            salary_growth_bps = excluded.salary_growth_bps,
            expected_return_bps = excluded.expected_return_bps,
            inflation_bps = excluded.inflation_bps,
            safe_withdrawal_bps = excluded.safe_withdrawal_bps,
            employee_401k_mode = excluded.employee_401k_mode,
            employee_401k_bps = excluded.employee_401k_bps,
            employee_401k_monthly_cents = excluded.employee_401k_monthly_cents,
            employer_match_mode = excluded.employer_match_mode,
            employer_match_rate_bps = excluded.employer_match_rate_bps,
            employer_match_cap_bps = excluded.employer_match_cap_bps,
            employer_base_bps = excluded.employer_base_bps,
            employer_match_monthly_cents = excluded.employer_match_monthly_cents,
            ira_monthly_cents = excluded.ira_monthly_cents,
            brokerage_monthly_cents = excluded.brokerage_monthly_cents,
            hsa_monthly_cents = excluded.hsa_monthly_cents,
            extra_monthly_cents = excluded.extra_monthly_cents,
            annual_lump_sum_cents = excluded.annual_lump_sum_cents,
            enforce_irs_401k_cap = excluded.enforce_irs_401k_cap,
            included_account_ids_json = excluded.included_account_ids_json,
            updated_at = datetime('now')
        "#,
    )
    .bind(current_age)
    .bind(retirement_age)
    .bind(req.annual_salary_cents.max(0))
    .bind(req.salary_growth_bps.clamp(0, 2500))
    .bind(req.expected_return_bps.clamp(-500, 3000))
    .bind(req.inflation_bps.clamp(0, 1500))
    .bind(req.safe_withdrawal_bps.clamp(100, 1200))
    .bind(emp_mode)
    .bind(req.employee_401k_bps.clamp(0, 10_000))
    .bind(req.employee_401k_monthly_cents.max(0))
    .bind(match_mode)
    .bind(req.employer_match_rate_bps.clamp(0, 30_000))
    .bind(req.employer_match_cap_bps.clamp(0, 10_000))
    .bind(req.employer_base_bps.clamp(0, 5000))
    .bind(req.employer_match_monthly_cents.max(0))
    .bind(req.ira_monthly_cents.max(0))
    .bind(req.brokerage_monthly_cents.max(0))
    .bind(req.hsa_monthly_cents.max(0))
    .bind(req.extra_monthly_cents.max(0))
    .bind(req.annual_lump_sum_cents.max(0))
    .bind(if req.enforce_irs_401k_cap { 1 } else { 0 })
    .bind(&included_json)
    .execute(pool)
    .await?;

    let mut saved = req.clone();
    saved.current_age = current_age;
    saved.retirement_age = retirement_age;
    saved.employee_401k_mode = emp_mode.to_string();
    saved.employer_match_mode = match_mode.to_string();
    Ok(saved)
}

/// Computes the complete Investments & Retirement overview (accounts, past performance,
/// itemized + aggregated holdings, asset/tax allocations, statements, and projection defaults).
pub async fn compute_investments_overview(
    pool: &SqlitePool,
    config: Option<&AppConfig>,
) -> AppResult<InvestmentsOverviewResponse> {
    ensure_initial_backfill(pool, config).await?;

    let accounts = sqlx::query_as::<_, Account>(
        r#"
        SELECT * FROM accounts
        WHERE is_archived = 0
          AND account_type IN ('investment', 'retirement', 'hsa')
        ORDER BY
            CASE account_type WHEN 'retirement' THEN 0 WHEN 'investment' THEN 1 ELSE 2 END,
            current_balance_cents DESC,
            name ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let statements = sqlx::query_as::<_, InvestmentStatement>(
        "SELECT * FROM investment_statements ORDER BY statement_date DESC, created_at DESC",
    )
    .fetch_all(pool)
    .await?;

    let all_holdings = sqlx::query_as::<_, InvestmentHolding>(
        "SELECT * FROM investment_holdings ORDER BY market_value_cents DESC, symbol ASC",
    )
    .fetch_all(pool)
    .await?;

    let snapshots = sqlx::query_as::<_, BalanceSnapshot>(
        r#"
        SELECT bs.*
        FROM balance_snapshots bs
        JOIN accounts a ON a.id = bs.account_id
        WHERE a.is_archived = 0
          AND a.account_type IN ('investment', 'retirement', 'hsa')
        ORDER BY bs.snapshot_date ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let paystubs = sqlx::query_as::<_, Paystub>(
        "SELECT * FROM paystubs ORDER BY pay_date DESC LIMIT 24",
    )
    .fetch_all(pool)
    .await?;

    let doc_names: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT id, original_filename FROM documents",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();

    let (unparsed_statement_docs,): (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(*)
        FROM documents d
        JOIN accounts a ON a.id = d.account_id
        WHERE d.status = 'committed'
          AND d.document_kind = 'balance_statement'
          AND a.account_type IN ('investment', 'retirement', 'hsa')
          AND NOT EXISTS (
              SELECT 1 FROM investment_statements s WHERE s.document_id = d.id
          )
        "#,
    )
    .fetch_one(pool)
    .await?;

    let acct_map: HashMap<&str, &Account> = accounts.iter().map(|a| (a.id.as_str(), a)).collect();

    // Count holdings per statement_id
    let mut holdings_count_by_stmt: HashMap<&str, usize> = HashMap::new();
    for h in &all_holdings {
        if let Some(ref sid) = h.statement_id {
            *holdings_count_by_stmt.entry(sid.as_str()).or_insert(0) += 1;
        }
    }

    // Group statements by account_id (already ordered statement_date DESC)
    let mut stmts_by_acct: HashMap<&str, Vec<&InvestmentStatement>> = HashMap::new();
    for s in &statements {
        stmts_by_acct
            .entry(s.account_id.as_str())
            .or_default()
            .push(s);
    }

    // Select current/latest holdings per account:
    // - Latest statement's holdings (by latest statement_date that actually has holdings)
    // - Plus any manual holdings (statement_id IS NULL)
    let mut active_holdings: Vec<&InvestmentHolding> = Vec::new();
    let mut holdings_by_acct: HashMap<&str, Vec<&InvestmentHolding>> = HashMap::new();

    for acct in &accounts {
        let acct_all: Vec<&InvestmentHolding> = all_holdings
            .iter()
            .filter(|h| h.account_id == acct.id)
            .collect();

        let latest_stmt_date = acct_all
            .iter()
            .filter(|h| h.statement_id.is_some())
            .map(|h| h.as_of_date.as_str())
            .max();

        let mut selected: Vec<&InvestmentHolding> = Vec::new();
        for h in acct_all {
            if h.statement_id.is_none() || latest_stmt_date == Some(h.as_of_date.as_str()) {
                selected.push(h);
            }
        }
        selected.sort_by(|a, b| b.market_value_cents.cmp(&a.market_value_cents));
        for h in &selected {
            active_holdings.push(*h);
        }
        holdings_by_acct.insert(acct.id.as_str(), selected);
    }

    let total_value_cents: i64 = accounts.iter().map(|a| a.current_balance_cents).sum();
    let brokerage_value_cents: i64 = accounts
        .iter()
        .filter(|a| a.account_type == "investment")
        .map(|a| a.current_balance_cents)
        .sum();
    let retirement_value_cents: i64 = accounts
        .iter()
        .filter(|a| a.account_type == "retirement")
        .map(|a| a.current_balance_cents)
        .sum();
    let hsa_value_cents: i64 = accounts
        .iter()
        .filter(|a| a.account_type == "hsa")
        .map(|a| a.current_balance_cents)
        .sum();

    let ytd_year: i32 = statements
        .first()
        .and_then(|s| s.statement_date.get(0..4))
        .and_then(|y| y.parse::<i32>().ok())
        .unwrap_or_else(crate::date_util::current_year);
    let ytd_prefix = format!("{ytd_year:04}-");

    // Per-account summaries
    let mut account_summaries: Vec<InvestmentAccountSummary> = Vec::new();
    let mut total_cash_cents: i64 = 0;
    let mut total_securities_cents: i64 = 0;
    let mut total_vested_cents: i64 = 0;
    let mut total_cost_basis_cents: i64 = 0;
    let mut total_unrealized_gain_cents: i64 = 0;
    let mut cost_basis_coverage_value_cents: i64 = 0;
    let mut ytd_employee_contributions_cents: i64 = 0;
    let mut ytd_employer_contributions_cents: i64 = 0;
    let mut ytd_dividends_cents: i64 = 0;
    let mut ytd_gain_loss_cents: i64 = 0;
    let mut est_annual_dividend_income_cents: i64 = 0;
    let mut latest_period_begin_sum: i64 = 0;
    let mut latest_period_flows_sum: i64 = 0;
    let mut latest_period_gain_sum: i64 = 0;
    let mut latest_period_change_sum: i64 = 0;

    for acct in &accounts {
        let tb = infer_tax_bucket(&acct.account_type, &acct.name);
        let (tb_label, _) = tax_bucket_meta(tb);
        let acct_stmts = stmts_by_acct.get(acct.id.as_str()).cloned().unwrap_or_default();
        let latest_stmt = acct_stmts.first().copied();
        let acct_holdings = holdings_by_acct
            .get(acct.id.as_str())
            .cloned()
            .unwrap_or_default();

        let holdings_val_sum: i64 = acct_holdings.iter().map(|h| h.market_value_cents).sum();
        let cash_bal = latest_stmt.map(|s| s.cash_balance_cents).unwrap_or(0);
        let sec_val = latest_stmt
            .map(|s| s.securities_value_cents)
            .filter(|v| *v != 0)
            .unwrap_or_else(|| {
                if holdings_val_sum > 0 {
                    holdings_val_sum
                } else {
                    acct.current_balance_cents - cash_bal
                }
            });

        total_cash_cents += cash_bal;
        total_securities_cents += sec_val;

        let vested = latest_stmt.and_then(|s| s.vested_balance_cents);
        total_vested_cents += vested.unwrap_or(acct.current_balance_cents);

        // Cost basis & unrealized gain from holdings that report cost basis
        let cb_holdings: Vec<&&InvestmentHolding> = acct_holdings
            .iter()
            .filter(|h| h.cost_basis_cents.is_some())
            .collect();
        let (acct_cb, acct_ug, acct_ug_pct) = if !cb_holdings.is_empty() {
            let cb: i64 = cb_holdings.iter().filter_map(|h| h.cost_basis_cents).sum();
            let mv: i64 = cb_holdings.iter().map(|h| h.market_value_cents).sum();
            let ug: i64 = cb_holdings
                .iter()
                .map(|h| h.unrealized_gain_cents.unwrap_or(h.market_value_cents - h.cost_basis_cents.unwrap_or(0)))
                .sum();
            total_cost_basis_cents += cb;
            total_unrealized_gain_cents += ug;
            cost_basis_coverage_value_cents += mv;
            let pct = if cb > 0 {
                Some((ug as f64 / cb as f64) * 100.0)
            } else {
                None
            };
            (Some(cb), Some(ug), pct)
        } else {
            (None, None, None)
        };

        // YTD figures from latest statement in ytd_year
        let latest_ytd_stmt = acct_stmts
            .iter()
            .find(|s| s.statement_date.starts_with(&ytd_prefix))
            .copied();
        let acct_ytd_emp = latest_ytd_stmt
            .map(|s| s.ytd_employee_contributions_cents)
            .unwrap_or(0);
        let acct_ytd_er = latest_ytd_stmt
            .map(|s| s.ytd_employer_contributions_cents)
            .unwrap_or(0);
        let acct_ytd_div = latest_ytd_stmt.map(|s| s.ytd_dividends_cents).unwrap_or(0);
        let acct_ytd_gain = latest_ytd_stmt.map(|s| s.ytd_gain_loss_cents).unwrap_or(0);

        // Compute YTD return % if prior_year_end_value_cents is present
        let ytd_return_pct = latest_ytd_stmt.and_then(|s| {
            let b0 = s.prior_year_end_value_cents?;
            let flows = s.ytd_employee_contributions_cents + s.ytd_employer_contributions_cents;
            let gain = if s.ytd_gain_loss_cents != 0 {
                s.ytd_gain_loss_cents
            } else {
                s.ending_balance_cents - b0 - flows
            };
            modified_dietz_return_pct(b0, flows, gain)
        });

        let latest_period_return_pct = latest_stmt.and_then(|s| {
            let gain = if s.gain_loss_cents != 0 {
                s.gain_loss_cents
            } else {
                s.ending_balance_cents - s.beginning_balance_cents - s.net_transfers_cents
            };
            modified_dietz_return_pct(s.beginning_balance_cents, s.net_transfers_cents, gain)
        });

        if let Some(s) = latest_stmt
            && s.beginning_balance_cents > 0
        {
            latest_period_begin_sum += s.beginning_balance_cents;
            latest_period_flows_sum += s.net_transfers_cents;
            latest_period_gain_sum += s.gain_loss_cents;
            latest_period_change_sum += s.ending_balance_cents - s.beginning_balance_cents;
        }

        let acct_est_inc: i64 = {
            let from_holdings: i64 = acct_holdings
                .iter()
                .filter_map(|h| h.est_annual_income_cents)
                .sum();
            if from_holdings > 0 {
                from_holdings
            } else {
                latest_stmt
                    .map(|s| s.estimated_annual_income_cents)
                    .unwrap_or(0)
            }
        };

        ytd_employee_contributions_cents += acct_ytd_emp;
        ytd_employer_contributions_cents += acct_ytd_er;
        ytd_dividends_cents += acct_ytd_div;
        ytd_gain_loss_cents += acct_ytd_gain;
        est_annual_dividend_income_cents += acct_est_inc;

        let share_pct = if total_value_cents > 0 {
            (acct.current_balance_cents as f64 / total_value_cents as f64) * 100.0
        } else {
            0.0
        };

        account_summaries.push(InvestmentAccountSummary {
            account: acct.clone(),
            tax_bucket: tb.to_string(),
            tax_bucket_label: tb_label.to_string(),
            latest_document_id: latest_stmt.and_then(|s| s.document_id.clone()),
            latest_statement: latest_stmt.cloned(),
            statement_count: acct_stmts.len(),
            holdings_count: acct_holdings.len(),
            cash_balance_cents: cash_bal,
            securities_value_cents: sec_val,
            cost_basis_cents: acct_cb,
            unrealized_gain_cents: acct_ug,
            unrealized_gain_pct: acct_ug_pct,
            ytd_employee_contributions_cents: acct_ytd_emp,
            ytd_employer_contributions_cents: acct_ytd_er,
            ytd_dividends_cents: acct_ytd_div,
            ytd_gain_loss_cents: acct_ytd_gain,
            ytd_return_pct,
            latest_period_return_pct,
            est_annual_income_cents: acct_est_inc,
            vested_balance_cents: vested,
            share_of_portfolio_pct: share_pct,
        });
    }

    // If no investment statements recorded YTD employee 401k/HSA contributions, supplement from paystubs for ytd_year
    let ytd_ps_401k: i64 = paystubs
        .iter()
        .filter(|p| p.pay_date.starts_with(&ytd_prefix))
        .map(|p| p.retirement_401k_cents)
        .sum();
    let ytd_ps_match: i64 = paystubs
        .iter()
        .filter(|p| p.pay_date.starts_with(&ytd_prefix))
        .map(|p| p.employer_match_cents)
        .sum();
    if ytd_employee_contributions_cents == 0 && ytd_ps_401k > 0 {
        ytd_employee_contributions_cents = ytd_ps_401k;
    }
    if ytd_employer_contributions_cents == 0 && ytd_ps_match > 0 {
        ytd_employer_contributions_cents = ytd_ps_match;
    }

    // Gross holdings value for weight calculations
    let total_holdings_mv: i64 = active_holdings.iter().map(|h| h.market_value_cents).sum();
    let weight_base = if total_holdings_mv > 0 {
        total_holdings_mv
    } else {
        total_value_cents.max(1)
    };

    // Individual holding views
    let mut holding_views: Vec<InvestmentHoldingView> = Vec::with_capacity(active_holdings.len());
    for h in &active_holdings {
        let Some(acct) = acct_map.get(h.account_id.as_str()) else {
            continue;
        };
        let tb = infer_tax_bucket(&acct.account_type, &acct.name);
        let (ac_label, _) = asset_class_meta(&h.asset_class);
        let ug_pct = match (h.cost_basis_cents, h.unrealized_gain_cents) {
            (Some(cb), Some(ug)) if cb > 0 => Some((ug as f64 / cb as f64) * 100.0),
            (Some(cb), None) if cb > 0 => {
                Some(((h.market_value_cents - cb) as f64 / cb as f64) * 100.0)
            }
            _ => None,
        };
        holding_views.push(InvestmentHoldingView {
            holding: (*h).clone(),
            account_name: acct.name.clone(),
            account_type: acct.account_type.clone(),
            tax_bucket: tb.to_string(),
            asset_class_label: ac_label.to_string(),
            portfolio_weight_pct: (h.market_value_cents as f64 / weight_base as f64) * 100.0,
            unrealized_gain_pct: ug_pct,
        });
    }
    holding_views.sort_by(|a, b| {
        b.holding
            .market_value_cents
            .cmp(&a.holding.market_value_cents)
    });

    // Aggregated holdings across accounts by symbol
    let mut agg_map: BTreeMap<String, Vec<&InvestmentHoldingView>> = BTreeMap::new();
    for hv in &holding_views {
        agg_map
            .entry(hv.holding.symbol.to_uppercase())
            .or_default()
            .push(hv);
    }
    let mut aggregated_holdings: Vec<AggregatedHolding> = Vec::with_capacity(agg_map.len());
    for (sym, rows) in agg_map {
        let total_qty: f64 = rows.iter().map(|r| r.holding.quantity).sum();
        let total_mv: i64 = rows.iter().map(|r| r.holding.market_value_cents).sum();
        let weighted_price_cents = if total_qty > 0.00001 {
            (total_mv as f64 / total_qty).round() as i64
        } else {
            rows.first().map(|r| r.holding.price_cents).unwrap_or(0)
        };
        let cb_rows: Vec<&&InvestmentHoldingView> = rows
            .iter()
            .filter(|r| r.holding.cost_basis_cents.is_some())
            .collect();
        let (total_cb, total_ug, ug_pct) = if !cb_rows.is_empty() && cb_rows.len() == rows.len() {
            let cb: i64 = cb_rows
                .iter()
                .filter_map(|r| r.holding.cost_basis_cents)
                .sum();
            let ug: i64 = cb_rows
                .iter()
                .map(|r| {
                    r.holding.unrealized_gain_cents.unwrap_or(
                        r.holding.market_value_cents - r.holding.cost_basis_cents.unwrap_or(0),
                    )
                })
                .sum();
            let pct = if cb > 0 {
                Some((ug as f64 / cb as f64) * 100.0)
            } else {
                None
            };
            (Some(cb), Some(ug), pct)
        } else {
            (None, None, None)
        };
        let total_inc: i64 = rows
            .iter()
            .filter_map(|r| r.holding.est_annual_income_cents)
            .sum();
        let eff_yield = if total_inc > 0 && total_mv > 0 {
            Some((total_inc as f64 / total_mv as f64) * 100.0)
        } else {
            let yield_vals: Vec<i64> = rows.iter().filter_map(|r| r.holding.yield_bps).collect();
            if !yield_vals.is_empty() {
                Some(yield_vals[0] as f64 / 100.0)
            } else {
                None
            }
        };

        // Pick longest descriptive name
        let best = rows
            .iter()
            .max_by_key(|r| r.holding.name.len())
            .copied()
            .unwrap();

        let slices = rows
            .iter()
            .map(|r| HoldingAccountSlice {
                account_id: r.holding.account_id.clone(),
                account_name: r.account_name.clone(),
                tax_bucket: r.tax_bucket.clone(),
                quantity: r.holding.quantity,
                market_value_cents: r.holding.market_value_cents,
            })
            .collect();

        aggregated_holdings.push(AggregatedHolding {
            symbol: sym,
            name: best.holding.name.clone(),
            asset_class: best.holding.asset_class.clone(),
            asset_class_label: best.asset_class_label.clone(),
            total_quantity: total_qty,
            weighted_price_cents,
            total_market_value_cents: total_mv,
            total_cost_basis_cents: total_cb,
            total_unrealized_gain_cents: total_ug,
            unrealized_gain_pct: ug_pct,
            total_est_annual_income_cents: total_inc,
            effective_yield_pct: eff_yield,
            portfolio_weight_pct: (total_mv as f64 / weight_base as f64) * 100.0,
            accounts: slices,
        });
    }
    aggregated_holdings.sort_by(|a, b| b.total_market_value_cents.cmp(&a.total_market_value_cents));

    // Asset class allocation (positive holdings + positive uninvested cash + any unitemized accounts)
    let mut ac_totals: HashMap<String, (i64, usize)> = HashMap::new();
    for hv in &holding_views {
        if hv.holding.market_value_cents > 0 {
            let entry = ac_totals
                .entry(hv.holding.asset_class.clone())
                .or_insert((0, 0));
            entry.0 += hv.holding.market_value_cents;
            entry.1 += 1;
        }
    }
    for acc_sum in &account_summaries {
        if acc_sum.holdings_count == 0 && acc_sum.account.current_balance_cents > 0 {
            let entry = ac_totals.entry("unitemized".to_string()).or_insert((0, 0));
            entry.0 += acc_sum.account.current_balance_cents;
            entry.1 += 1;
        } else if acc_sum.cash_balance_cents > 0 {
            // Avoid double-counting cash if account already has a 'cash' holding (e.g. Schwab Stable Value)
            let has_cash_holding = holdings_by_acct
                .get(acc_sum.account.id.as_str())
                .is_some_and(|hs| hs.iter().any(|h| h.asset_class == "cash"));
            if !has_cash_holding {
                let entry = ac_totals.entry("cash".to_string()).or_insert((0, 0));
                entry.0 += acc_sum.cash_balance_cents;
                entry.1 += 1;
            }
        }
    }
    let ac_sum_total: i64 = ac_totals.values().map(|(v, _)| *v).sum();
    let mut asset_allocation: Vec<AllocationBucket> = ac_totals
        .into_iter()
        .map(|(k, (v, cnt))| {
            let (label, color) = asset_class_meta(&k);
            AllocationBucket {
                key: k,
                label: label.to_string(),
                color: color.to_string(),
                value_cents: v,
                pct: if ac_sum_total > 0 {
                    (v as f64 / ac_sum_total as f64) * 100.0
                } else {
                    0.0
                },
                count: cnt,
            }
        })
        .collect();
    asset_allocation.sort_by(|a, b| b.value_cents.cmp(&a.value_cents));

    // Tax bucket allocation
    let mut tb_totals: HashMap<String, (i64, usize)> = HashMap::new();
    for acc_sum in &account_summaries {
        if acc_sum.account.current_balance_cents > 0 {
            let entry = tb_totals
                .entry(acc_sum.tax_bucket.clone())
                .or_insert((0, 0));
            entry.0 += acc_sum.account.current_balance_cents;
            entry.1 += 1;
        }
    }
    let tb_sum_total: i64 = tb_totals.values().map(|(v, _)| *v).sum();
    let mut tax_bucket_allocation: Vec<AllocationBucket> = tb_totals
        .into_iter()
        .map(|(k, (v, cnt))| {
            let (label, color) = tax_bucket_meta(&k);
            AllocationBucket {
                key: k,
                label: label.to_string(),
                color: color.to_string(),
                value_cents: v,
                pct: if tb_sum_total > 0 {
                    (v as f64 / tb_sum_total as f64) * 100.0
                } else {
                    0.0
                },
                count: cnt,
            }
        })
        .collect();
    tax_bucket_allocation.sort_by(|a, b| b.value_cents.cmp(&a.value_cents));

    // Statement views
    let statement_views: Vec<InvestmentStatementView> = statements
        .iter()
        .map(|s| {
            let (acct_name, acct_type, tb) = acct_map
                .get(s.account_id.as_str())
                .map(|a| {
                    (
                        a.name.clone(),
                        a.account_type.clone(),
                        infer_tax_bucket(&a.account_type, &a.name).to_string(),
                    )
                })
                .unwrap_or_else(|| ("Account".to_string(), "investment".to_string(), "taxable".to_string()));
            let doc_fname = s
                .document_id
                .as_ref()
                .and_then(|did| doc_names.get(did))
                .cloned();
            let h_cnt = holdings_count_by_stmt
                .get(s.id.as_str())
                .copied()
                .unwrap_or(0);
            let gain = if s.gain_loss_cents != 0 {
                s.gain_loss_cents
            } else {
                s.ending_balance_cents - s.beginning_balance_cents - s.net_transfers_cents
            };
            let ret = modified_dietz_return_pct(
                s.beginning_balance_cents,
                s.net_transfers_cents,
                gain,
            );
            InvestmentStatementView {
                statement: s.clone(),
                account_name: acct_name,
                account_type: acct_type,
                tax_bucket: tb,
                document_filename: doc_fname,
                holdings_count: h_cnt,
                period_return_pct: ret,
            }
        })
        .collect();

    // Monthly performance history combining investment_statements + balance_snapshots
    let performance_history = build_performance_history(&accounts, &statements, &snapshots);

    // Compute overall KPIs
    let total_unrealized_gain_pct = if total_cost_basis_cents > 0 {
        Some((total_unrealized_gain_cents as f64 / total_cost_basis_cents as f64) * 100.0)
    } else {
        None
    };

    let income_eligible_mv: i64 = active_holdings
        .iter()
        .filter(|h| h.est_annual_income_cents.is_some())
        .map(|h| h.market_value_cents)
        .sum();
    let portfolio_yield_pct = if est_annual_dividend_income_cents > 0 && income_eligible_mv > 0 {
        Some((est_annual_dividend_income_cents as f64 / income_eligible_mv as f64) * 100.0)
    } else {
        None
    };

    let latest_period_return_pct = modified_dietz_return_pct(
        latest_period_begin_sum,
        latest_period_flows_sum,
        latest_period_gain_sum,
    );

    let summary = PortfolioSummaryKpis {
        total_value_cents,
        brokerage_value_cents,
        retirement_value_cents,
        hsa_value_cents,
        total_cash_cents,
        total_securities_cents,
        total_vested_cents,
        unvested_cents: (total_value_cents - total_vested_cents).max(0),
        total_cost_basis_cents,
        total_unrealized_gain_cents,
        total_unrealized_gain_pct,
        cost_basis_coverage_value_cents,
        ytd_year,
        ytd_employee_contributions_cents,
        ytd_employer_contributions_cents,
        ytd_dividends_cents,
        ytd_gain_loss_cents,
        est_annual_dividend_income_cents,
        portfolio_yield_pct,
        latest_period_change_cents: latest_period_change_sum,
        latest_period_return_pct,
    };

    let detected_defaults = detect_contribution_defaults(&paystubs, &statements, &accounts);

    let saved_settings = sqlx::query_as::<_, InvestmentProjectionSettings>(
        "SELECT * FROM investment_projection_settings WHERE id = 'default'",
    )
    .fetch_optional(pool)
    .await?;

    let projection_settings = match saved_settings {
        Some(row) => projection_row_to_payload(row, &accounts),
        None => default_projection_settings(&detected_defaults, &accounts),
    };

    Ok(InvestmentsOverviewResponse {
        summary,
        accounts: account_summaries,
        performance_history,
        holdings: holding_views,
        aggregated_holdings,
        asset_allocation,
        tax_bucket_allocation,
        statements: statement_views,
        detected_defaults,
        projection_settings,
        unparsed_statement_docs: unparsed_statement_docs as usize,
    })
}

fn build_performance_history(
    accounts: &[Account],
    statements: &[InvestmentStatement],
    snapshots: &[BalanceSnapshot],
) -> Vec<InvestmentPerformancePoint> {
    if accounts.is_empty() {
        return Vec::new();
    }

    // Collect all YYYY-MM buckets present in statements or balance_snapshots
    let mut months: BTreeSet<String> = BTreeSet::new();
    // Per account: map month -> (date, balance_cents)
    let mut monthly_bal: HashMap<&str, BTreeMap<String, (String, i64)>> = HashMap::new();

    for snap in snapshots {
        if let Some(ym) = crate::date_util::ym_prefix(&snap.snapshot_date) {
            let ym = ym.to_string();
            months.insert(ym.clone());
            let entry = monthly_bal
                .entry(snap.account_id.as_str())
                .or_default()
                .entry(ym)
                .or_insert_with(|| (snap.snapshot_date.clone(), snap.balance_cents));
            if snap.snapshot_date >= entry.0 {
                *entry = (snap.snapshot_date.clone(), snap.balance_cents);
            }
        }
    }

    // Statements override/supplement monthly balances and contribute period flows
    let mut flows_by_month: HashMap<String, (i64, i64, i64, i64, i64)> = HashMap::new();
    for s in statements {
        if let Some(ym) = crate::date_util::ym_prefix(&s.statement_date) {
            let ym = ym.to_string();
            months.insert(ym.clone());
            let entry = monthly_bal
                .entry(s.account_id.as_str())
                .or_default()
                .entry(ym.clone())
                .or_insert_with(|| (s.statement_date.clone(), s.ending_balance_cents));
            if s.statement_date >= entry.0 {
                *entry = (s.statement_date.clone(), s.ending_balance_cents);
            }

            let fl = flows_by_month.entry(ym).or_insert((0, 0, 0, 0, 0));
            fl.0 += s.employee_contributions_cents;
            fl.1 += s.employer_contributions_cents;
            fl.2 += s.dividends_cents;
            fl.3 += s.fees_cents;
            fl.4 += s.gain_loss_cents;
        }
    }

    if months.is_empty() {
        let cur_ym = crate::date_util::current_ym();
        months.insert(cur_ym);
    }

    let mut points: Vec<InvestmentPerformancePoint> = Vec::with_capacity(months.len());
    let mut last_known: HashMap<&str, i64> = HashMap::new();

    for ym in months {
        let mut brokerage_cents: i64 = 0;
        let mut retirement_cents: i64 = 0;
        let mut hsa_cents: i64 = 0;
        let mut by_account: HashMap<String, i64> = HashMap::new();

        for acct in accounts {
            let bal = if let Some(m) = monthly_bal.get(acct.id.as_str())
                && let Some((_, v)) = m.get(&ym)
            {
                last_known.insert(acct.id.as_str(), *v);
                *v
            } else if let Some(&prev) = last_known.get(acct.id.as_str()) {
                prev
            } else {
                // Account had no observation yet in this early month
                0
            };

            if bal != 0 {
                by_account.insert(acct.id.clone(), bal);
                match acct.account_type.as_str() {
                    "investment" => brokerage_cents += bal,
                    "retirement" => retirement_cents += bal,
                    "hsa" => hsa_cents += bal,
                    _ => {}
                }
            }
        }

        let (contrib, er_match, divs, fees, gain) =
            flows_by_month.get(&ym).copied().unwrap_or((0, 0, 0, 0, 0));

        points.push(InvestmentPerformancePoint {
            month: ym,
            total_value_cents: brokerage_cents + retirement_cents + hsa_cents,
            brokerage_cents,
            retirement_cents,
            hsa_cents,
            period_contributions_cents: contrib,
            period_employer_match_cents: er_match,
            period_dividends_cents: divs,
            period_fees_cents: fees,
            period_gain_loss_cents: gain,
            by_account,
        });
    }

    points
}
