use chrono::Utc;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::db::models::{Account, CategorizationRule, Category, Paystub};
use crate::error::AppResult;
use crate::services::ai::sanitizer::{cents_to_dollars, sanitize_text_pii};
use crate::services::ai::tools::definitions::ToolExecutionOutcome;
use crate::services::ai::tools::navigation::build_validated_navigation;
use crate::services::analytics::{
    compute_bills_for_month, compute_current_net_worth, compute_dashboard_overview,
    compute_net_worth_history, default_current_month, OverviewRequest, OverviewTimeframe,
};
use crate::services::investments::compute_investments_overview;
use crate::services::reports::{
    compute_mortgage_overview, compute_taxes_overview, mortgage_pi_shares, summarize_paystubs,
};

pub async fn build_sanitized_catalog(pool: &SqlitePool) -> AppResult<Value> {
    let categories: Vec<(String, String, Option<i64>)> = sqlx::query_as(
        "SELECT name, kind, monthly_budget_cents FROM categories ORDER BY sort_order ASC, name ASC",
    )
    .fetch_all(pool)
    .await?;

    let accounts: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT name, account_type, account_class, current_balance_cents FROM accounts WHERE is_archived = 0 ORDER BY account_class ASC, name ASC",
    )
    .fetch_all(pool)
    .await?;

    let (tx_count, min_tx_date, max_tx_date): (i64, Option<String>, Option<String>) =
        sqlx::query_as("SELECT COUNT(*), MIN(tx_date), MAX(tx_date) FROM transactions")
            .fetch_one(pool)
            .await?;

    let paystub_years: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT substr(pay_date, 1, 4) AS y FROM paystubs ORDER BY y DESC",
    )
    .fetch_all(pool)
    .await?;

    let tax_years: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT tax_year FROM (SELECT tax_year FROM tax_returns UNION SELECT tax_year FROM w2_forms) ORDER BY tax_year DESC",
    )
    .fetch_all(pool)
    .await?;

    let (mortgage_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM mortgage_statements")
        .fetch_one(pool)
        .await?;

    let (bill_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM recurring_bills WHERE is_active = 1")
            .fetch_one(pool)
            .await?;

    let (staged_docs,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM documents WHERE status = 'staged'")
            .fetch_one(pool)
            .await?;

    Ok(json!({
        "today": Utc::now().format("%Y-%m-%d").to_string(),
        "current_month": default_current_month(),
        "transaction_count": tx_count,
        "ledger_date_range": {
            "min": min_tx_date,
            "max": max_tx_date
        },
        "categories": categories.into_iter().map(|(name, kind, budget)| json!({
            "name": sanitize_text_pii(&name),
            "kind": kind,
            "monthly_budget_dollars": budget.map(cents_to_dollars)
        })).collect::<Vec<_>>(),
        "accounts": accounts.into_iter().map(|(name, atype, aclass, bal)| json!({
            "name": sanitize_text_pii(&name),
            "type": atype,
            "class": aclass,
            "balance_dollars": cents_to_dollars(bal)
        })).collect::<Vec<_>>(),
        "paystub_years": paystub_years.into_iter().map(|(y,)| y).collect::<Vec<_>>(),
        "tax_years": tax_years.into_iter().map(|(y,)| y).collect::<Vec<_>>(),
        "mortgage_statement_count": mortgage_count,
        "active_bill_count": bill_count,
        "pending_inbox_documents": staged_docs
    }))
}

pub(super) async fn resolve_category_id(pool: &SqlitePool, raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "__uncategorized__" || lower == "uncategorized" || lower == "no category" {
        return Ok(Some("__uncategorized__".to_string()));
    }
    let cats = sqlx::query_as::<_, Category>("SELECT * FROM categories ORDER BY sort_order ASC")
        .fetch_all(pool)
        .await?;
    // Exact ID or exact case-insensitive name
    if let Some(c) = cats
        .iter()
        .find(|c| c.id == trimmed || c.name.eq_ignore_ascii_case(trimmed))
    {
        return Ok(Some(c.id.clone()));
    }
    // Substring match
    if let Some(c) = cats
        .iter()
        .find(|c| c.name.to_ascii_lowercase().contains(&lower))
    {
        return Ok(Some(c.id.clone()));
    }
    Ok(None)
}

pub(super) async fn resolve_account_id(pool: &SqlitePool, raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    let accts = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE is_archived = 0")
        .fetch_all(pool)
        .await?;
    if let Some(a) = accts
        .iter()
        .find(|a| a.id == trimmed || a.name.eq_ignore_ascii_case(trimmed))
    {
        return Ok(Some(a.id.clone()));
    }
    if let Some(a) = accts.iter().find(|a| {
        a.name.to_ascii_lowercase().contains(&lower)
            || a.institution.to_ascii_lowercase().contains(&lower)
    }) {
        return Ok(Some(a.id.clone()));
    }
    Ok(None)
}

pub(super) async fn resolve_bill_id(pool: &SqlitePool, raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id, name FROM recurring_bills WHERE is_active = 1")
            .fetch_all(pool)
            .await?;
    if let Some((id, _)) = rows
        .iter()
        .find(|(id, name)| id == trimmed || name.eq_ignore_ascii_case(trimmed))
    {
        return Ok(Some(id.clone()));
    }
    if let Some((id, _)) = rows
        .iter()
        .find(|(_, name)| name.to_ascii_lowercase().contains(&lower))
    {
        return Ok(Some(id.clone()));
    }
    Ok(None)
}

pub async fn execute_tool(
    pool: &SqlitePool,
    tool_name: &str,
    args: &Value,
) -> AppResult<ToolExecutionOutcome> {
    match tool_name {
        "get_overview" => {
            let timeframe = OverviewTimeframe::parse(args["timeframe"].as_str())
                .unwrap_or(OverviewTimeframe::Month);
            let anchor_month = args["month"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(default_current_month);
            let req = OverviewRequest {
                timeframe,
                anchor_month,
                start_date: args["start_date"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
                end_date: args["end_date"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
            };
            let ov = compute_dashboard_overview(pool, &req).await?;
            let result = json!({
                "timeframe": ov.timeframe,
                "timeframe_label": ov.timeframe_label,
                "date_range": ov.date_range_label,
                "start_date": ov.start_date,
                "end_date": ov.end_date,
                "month_count": ov.month_count,
                "active_month_count": ov.active_month_count,
                "transaction_count": ov.transaction_count,
                "income_dollars": cents_to_dollars(ov.income_cents),
                "spending_dollars": cents_to_dollars(ov.spending_cents),
                "net_savings_dollars": cents_to_dollars(ov.net_savings_cents),
                "savings_rate_pct": (ov.savings_rate_pct * 10.0).round() / 10.0,
                "avg_monthly_income_dollars": cents_to_dollars(ov.avg_monthly_income_cents),
                "avg_monthly_spending_dollars": cents_to_dollars(ov.avg_monthly_spending_cents),
                "avg_monthly_savings_dollars": cents_to_dollars(ov.avg_monthly_savings_cents),
                "comparison_label": ov.comparison_label,
                "prev_period_spending_dollars": cents_to_dollars(ov.prev_month_spending_cents),
                "spending_delta_pct": ov.spending_delta_pct.map(|v| (v * 10.0).round() / 10.0),
                "prev_period_income_dollars": cents_to_dollars(ov.prev_income_cents),
                "income_delta_pct": ov.income_delta_pct.map(|v| (v * 10.0).round() / 10.0),
                "net_worth": {
                    "net_worth_dollars": cents_to_dollars(ov.net_worth.net_worth_cents),
                    "total_assets_dollars": cents_to_dollars(ov.net_worth.total_assets_cents),
                    "total_liabilities_dollars": cents_to_dollars(ov.net_worth.total_liabilities_cents),
                    "period_change_dollars": ov.net_worth.period_change_cents.map(cents_to_dollars),
                    "period_change_pct": ov.net_worth.period_change_pct.map(|v| (v * 10.0).round() / 10.0)
                },
                "spending_by_category": ov.spending_by_category.iter().map(|c| json!({
                    "category": sanitize_text_pii(&c.category_name),
                    "spent_dollars": cents_to_dollars(c.spent_cents),
                    "avg_monthly_dollars": cents_to_dollars(c.avg_monthly_spent_cents),
                    "period_budget_dollars": c.budget_cents.map(cents_to_dollars),
                    "monthly_budget_dollars": c.monthly_budget_cents.map(cents_to_dollars),
                    "percent_of_spending": (c.percent_of_spending * 10.0).round() / 10.0,
                    "tx_count": c.transaction_count
                })).collect::<Vec<_>>(),
                "top_merchants": ov.top_merchants.iter().take(12).map(|m| json!({
                    "merchant": sanitize_text_pii(&m.merchant),
                    "spent_dollars": cents_to_dollars(m.spent_cents),
                    "tx_count": m.transaction_count
                })).collect::<Vec<_>>(),
                "monthly_trends": ov.monthly_trends.iter().map(|t| json!({
                    "month": t.month,
                    "income_dollars": cents_to_dollars(t.income_cents),
                    "spending_dollars": cents_to_dollars(t.spending_cents),
                    "net_dollars": cents_to_dollars(t.net_cents),
                    "savings_rate_pct": (t.savings_rate_pct * 10.0).round() / 10.0
                })).collect::<Vec<_>>(),
                "timeframe_summaries": ov.timeframe_summaries.iter().map(|s| json!({
                    "key": s.key,
                    "label": s.label,
                    "date_range": s.date_range_label,
                    "income_dollars": cents_to_dollars(s.income_cents),
                    "spending_dollars": cents_to_dollars(s.spending_cents),
                    "avg_monthly_spending_dollars": cents_to_dollars(s.avg_monthly_spending_cents),
                    "net_savings_dollars": cents_to_dollars(s.net_savings_cents),
                    "savings_rate_pct": (s.savings_rate_pct * 10.0).round() / 10.0
                })).collect::<Vec<_>>()
            });
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "query_transactions" => {
            let result = run_query_transactions(pool, args).await?;
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "aggregate_transactions" => {
            let result = run_aggregate_transactions(pool, args).await?;
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "get_net_worth" => {
            let months = args["months"].as_i64().map(|m| m as i32).unwrap_or(12);
            let current = compute_current_net_worth(pool).await?;
            let history = compute_net_worth_history(pool, months).await?;
            let accounts = sqlx::query_as::<_, Account>(
                "SELECT * FROM accounts WHERE is_archived = 0 ORDER BY account_class ASC, current_balance_cents DESC",
            )
            .fetch_all(pool)
            .await?;

            let result = json!({
                "summary": {
                    "net_worth_dollars": cents_to_dollars(current.net_worth_cents),
                    "total_assets_dollars": cents_to_dollars(current.total_assets_cents),
                    "total_liabilities_dollars": cents_to_dollars(current.total_liabilities_cents),
                    "cash_dollars": cents_to_dollars(current.cash_cents),
                    "investments_dollars": cents_to_dollars(current.investments_cents),
                    "retirement_hsa_dollars": cents_to_dollars(current.retirement_cents),
                    "other_assets_dollars": cents_to_dollars(current.other_assets_cents),
                    "monthly_change_dollars": cents_to_dollars(current.monthly_change_cents)
                },
                "accounts": accounts.into_iter().map(|a| json!({
                    "name": sanitize_text_pii(&a.name),
                    "institution": sanitize_text_pii(&a.institution),
                    "type": a.account_type,
                    "class": a.account_class,
                    "balance_dollars": cents_to_dollars(a.current_balance_cents),
                    "balance_updated_at": a.balance_updated_at,
                    "include_in_net_worth": a.include_in_net_worth == 1
                })).collect::<Vec<_>>(),
                "history": history.into_iter().map(|p| json!({
                    "month": p.month,
                    "net_worth_dollars": cents_to_dollars(p.net_worth_cents),
                    "total_assets_dollars": cents_to_dollars(p.total_assets_cents),
                    "liabilities_dollars": cents_to_dollars(p.liabilities_cents),
                    "cash_dollars": cents_to_dollars(p.cash_cents),
                    "investments_dollars": cents_to_dollars(p.investments_cents),
                    "retirement_dollars": cents_to_dollars(p.retirement_cents)
                })).collect::<Vec<_>>()
            });
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "get_bills" => {
            let month = args["month"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(default_current_month);
            let status_filter = args["status_filter"].as_str().unwrap_or("all");
            let items = compute_bills_for_month(pool, &month).await?;
            let filtered: Vec<_> = items
                .iter()
                .filter(|b| match status_filter {
                    "paid" => b.status == "paid",
                    "upcoming" => b.status == "upcoming",
                    "overdue" => b.status == "overdue",
                    "awaiting" => b.status == "awaiting",
                    "not_due" => b.status == "not_due",
                    "anomalies" => b.is_anomaly,
                    _ => true,
                })
                .collect();
            let due: Vec<_> = filtered.iter().filter(|b| b.is_due_in_period).collect();

            let total_gross: i64 = due.iter().map(|b| b.actual_amount_cents).sum();
            let total_offsets: i64 = due.iter().map(|b| b.offset_amount_cents).sum();
            let total_net: i64 = due.iter().map(|b| b.net_amount_cents).sum();
            let total_paid_net: i64 = due
                .iter()
                .filter(|b| b.status == "paid")
                .map(|b| b.net_amount_cents)
                .sum();
            let monthly_equivalent: i64 = filtered.iter().map(|b| b.monthly_equivalent_cents).sum();
            let anomaly_count = filtered.iter().filter(|b| b.is_anomaly).count();

            let result = json!({
                "month": month,
                "status_filter": status_filter,
                "count": filtered.len(),
                "total_gross_dollars": cents_to_dollars(total_gross),
                "total_credit_offsets_dollars": cents_to_dollars(total_offsets),
                "total_net_dollars": cents_to_dollars(total_net),
                "total_paid_net_dollars": cents_to_dollars(total_paid_net),
                "remaining_net_dollars": cents_to_dollars(total_net - total_paid_net),
                "monthly_equivalent_dollars": cents_to_dollars(monthly_equivalent),
                "note": "Totals only include bills due in this month. status 'awaiting' = due date passed but statements not yet imported (not confirmed unpaid). status 'not_due' = non-monthly bill off-cycle this month.",
                "anomaly_count": anomaly_count,
                "bills": filtered.into_iter().map(|b| json!({
                    "name": sanitize_text_pii(&b.bill.name),
                    "category": b.category_name.as_deref().map(sanitize_text_pii),
                    "frequency": b.bill.frequency,
                    "due_date": b.due_date,
                    "due_this_month": b.is_due_in_period,
                    "cycle_paid": b.cycle_paid,
                    "next_due_date": b.next_due_date,
                    "status": b.status,
                    "status_detail": b.status_detail,
                    "monthly_equivalent_dollars": cents_to_dollars(b.monthly_equivalent_cents),
                    "autopay": b.bill.autopay == 1,
                    "gross_dollars": cents_to_dollars(b.actual_amount_cents),
                    "offset_dollars": cents_to_dollars(b.offset_amount_cents),
                    "offset_label": sanitize_text_pii(&b.bill.offset_label),
                    "net_dollars": cents_to_dollars(b.net_amount_cents),
                    "avg_6m_dollars": b.avg_6m_cents.map(cents_to_dollars),
                    "drift_pct": b.drift_pct.map(|d| (d * 10.0).round() / 10.0),
                    "is_anomaly": b.is_anomaly,
                    "paid_date": b.paid_date
                })).collect::<Vec<_>>()
            });
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "get_mortgages" => {
            let overview = compute_mortgage_overview(pool, Some(24)).await?;
            let latest = overview.latest.as_ref().map(|m| {
                let (p_raw, i_raw) = mortgage_pi_shares(m);
                json!({
                    "servicer": sanitize_text_pii(&m.servicer),
                    "statement_date": m.statement_date,
                    "due_date": m.due_date,
                    "apr_pct": (m.interest_rate_millipct as f64) / 1000.0,
                    "unpaid_principal_dollars": cents_to_dollars(m.unpaid_principal_cents),
                    "escrow_balance_dollars": cents_to_dollars(m.escrow_balance_cents),
                    "monthly_payment_dollars": cents_to_dollars(m.payment_due_cents),
                    "principal_due_dollars": cents_to_dollars(m.principal_due_cents),
                    "interest_due_dollars": cents_to_dollars(m.interest_due_cents),
                    "escrow_due_dollars": cents_to_dollars(m.escrow_due_cents),
                    "principal_share_of_pi_pct": (p_raw * 10.0).round() / 10.0,
                    "interest_share_of_pi_pct": (i_raw * 10.0).round() / 10.0,
                    "ytd_principal_dollars": cents_to_dollars(m.ytd_principal_cents),
                    "ytd_interest_dollars": cents_to_dollars(m.ytd_interest_cents),
                    "ytd_escrow_dollars": cents_to_dollars(m.ytd_escrow_cents)
                })
            });

            let result = json!({
                "statement_count": overview.statements.len(),
                "latest": latest,
                "history": overview.statements.iter().take(12).map(|m| json!({
                    "statement_date": m.statement_date,
                    "servicer": sanitize_text_pii(&m.servicer),
                    "unpaid_principal_dollars": cents_to_dollars(m.unpaid_principal_cents),
                    "payment_due_dollars": cents_to_dollars(m.payment_due_cents),
                    "principal_due_dollars": cents_to_dollars(m.principal_due_cents),
                    "interest_due_dollars": cents_to_dollars(m.interest_due_cents),
                    "escrow_due_dollars": cents_to_dollars(m.escrow_due_cents)
                })).collect::<Vec<_>>()
            });
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "get_paystubs" => {
            let year_opt = args["year"].as_i64().map(|y| y as i32);
            let rows = if let Some(y) = year_opt {
                let prefix = format!("{y:04}");
                sqlx::query_as::<_, Paystub>(
                    "SELECT * FROM paystubs WHERE substr(pay_date, 1, 4) = ?1 ORDER BY pay_date DESC",
                )
                .bind(&prefix)
                .fetch_all(pool)
                .await?
            } else {
                sqlx::query_as::<_, Paystub>(
                    "SELECT * FROM paystubs ORDER BY pay_date DESC LIMIT 60",
                )
                .fetch_all(pool)
                .await?
            };

            let mut by_year: std::collections::BTreeMap<String, Vec<&Paystub>> =
                std::collections::BTreeMap::new();
            for p in &rows {
                let y: String = p.pay_date.chars().take(4).collect();
                by_year.entry(y).or_default().push(p);
            }

            let yearly_summaries: Vec<Value> = by_year
                .into_iter()
                .rev()
                .map(|(yr, list)| {
                    let yr_num = yr.parse::<i32>().unwrap_or(0);
                    let sum = summarize_paystubs(yr_num, list.iter().copied());
                    json!({
                        "year": yr,
                        "paystub_count": sum.paystub_count,
                        "gross_pay_dollars": cents_to_dollars(sum.gross_pay_cents),
                        "net_pay_dollars": cents_to_dollars(sum.net_pay_cents),
                        "total_taxes_dollars": cents_to_dollars(sum.total_taxes_cents),
                        "federal_tax_dollars": cents_to_dollars(sum.federal_tax_cents),
                        "state_tax_dollars": cents_to_dollars(sum.state_tax_cents),
                        "fica_tax_dollars": cents_to_dollars(sum.fica_tax_cents),
                        "medicare_tax_dollars": cents_to_dollars(sum.medicare_tax_cents),
                        "retirement_401k_dollars": cents_to_dollars(sum.retirement_401k_cents),
                        "hsa_dollars": cents_to_dollars(sum.hsa_cents),
                        "health_insurance_dollars": cents_to_dollars(sum.health_insurance_cents),
                        "employer_match_dollars": cents_to_dollars(sum.employer_match_cents),
                        "effective_tax_rate_pct": (sum.effective_tax_rate_pct * 10.0).round() / 10.0,
                        "take_home_rate_pct": (sum.take_home_rate_pct * 10.0).round() / 10.0
                    })
                })
                .collect();

            let result = json!({
                "filter_year": year_opt,
                "yearly_summaries": yearly_summaries,
                "recent_paystubs": rows.iter().take(20).map(|p| json!({
                    "pay_date": p.pay_date,
                    "employer": sanitize_text_pii(&p.employer),
                    "gross_dollars": cents_to_dollars(p.gross_pay_cents),
                    "net_dollars": cents_to_dollars(p.net_pay_cents),
                    "total_taxes_dollars": cents_to_dollars(
                        p.federal_tax_cents + p.state_tax_cents + p.fica_tax_cents + p.medicare_tax_cents
                    ),
                    "retirement_401k_dollars": cents_to_dollars(p.retirement_401k_cents),
                    "hsa_dollars": cents_to_dollars(p.hsa_cents),
                    "employer_match_dollars": cents_to_dollars(p.employer_match_cents)
                })).collect::<Vec<_>>()
            });
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "get_investments" => {
            let acct_filter = if let Some(acct_name) = args["account"].as_str() {
                resolve_account_id(pool, acct_name).await?
            } else {
                None
            };
            let ov = compute_investments_overview(pool, None).await?;
            let accounts_json: Vec<Value> = ov
                .accounts
                .iter()
                .filter(|a| acct_filter.as_deref().is_none_or(|fid| a.account.id == fid))
                .map(|a| {
                    json!({
                        "account": sanitize_text_pii(&a.account.name),
                        "institution": sanitize_text_pii(&a.account.institution),
                        "type": a.account.account_type,
                        "tax_bucket": a.tax_bucket_label,
                        "balance_dollars": cents_to_dollars(a.account.current_balance_cents),
                        "share_of_portfolio_pct": (a.share_of_portfolio_pct * 10.0).round() / 10.0,
                        "cash_balance_dollars": cents_to_dollars(a.cash_balance_cents),
                        "securities_dollars": cents_to_dollars(a.securities_value_cents),
                        "cost_basis_dollars": a.cost_basis_cents.map(cents_to_dollars),
                        "unrealized_gain_dollars": a.unrealized_gain_cents.map(cents_to_dollars),
                        "unrealized_gain_pct": a.unrealized_gain_pct.map(|v| (v * 10.0).round() / 10.0),
                        "ytd_employee_contributions_dollars": cents_to_dollars(a.ytd_employee_contributions_cents),
                        "ytd_employer_match_dollars": cents_to_dollars(a.ytd_employer_contributions_cents),
                        "ytd_dividends_dollars": cents_to_dollars(a.ytd_dividends_cents),
                        "ytd_gain_loss_dollars": cents_to_dollars(a.ytd_gain_loss_cents),
                        "ytd_return_pct": a.ytd_return_pct.map(|v| (v * 10.0).round() / 10.0),
                        "latest_period_return_pct": a.latest_period_return_pct.map(|v| (v * 10.0).round() / 10.0),
                        "vested_balance_dollars": a.vested_balance_cents.map(cents_to_dollars),
                        "est_annual_dividend_dollars": cents_to_dollars(a.est_annual_income_cents),
                        "holdings_count": a.holdings_count
                    })
                })
                .collect();

            let top_holdings_json: Vec<Value> = if let Some(ref fid) = acct_filter {
                ov.holdings
                    .iter()
                    .filter(|h| &h.holding.account_id == fid)
                    .take(20)
                    .map(|h| {
                        json!({
                            "symbol": h.holding.symbol,
                            "name": sanitize_text_pii(&h.holding.name),
                            "asset_class": h.asset_class_label,
                            "quantity": (h.holding.quantity * 1000.0).round() / 1000.0,
                            "market_value_dollars": cents_to_dollars(h.holding.market_value_cents),
                            "cost_basis_dollars": h.holding.cost_basis_cents.map(cents_to_dollars),
                            "unrealized_gain_dollars": h.holding.unrealized_gain_cents.map(cents_to_dollars),
                            "portfolio_weight_pct": (h.portfolio_weight_pct * 10.0).round() / 10.0
                        })
                    })
                    .collect()
            } else {
                ov.aggregated_holdings
                    .iter()
                    .take(20)
                    .map(|h| {
                        json!({
                            "symbol": h.symbol,
                            "name": sanitize_text_pii(&h.name),
                            "asset_class": h.asset_class_label,
                            "total_quantity": (h.total_quantity * 1000.0).round() / 1000.0,
                            "market_value_dollars": cents_to_dollars(h.total_market_value_cents),
                            "portfolio_weight_pct": (h.portfolio_weight_pct * 10.0).round() / 10.0,
                            "est_annual_income_dollars": cents_to_dollars(h.total_est_annual_income_cents),
                            "accounts_count": h.accounts.len()
                        })
                    })
                    .collect()
            };

            let result = json!({
                "summary": {
                    "total_portfolio_dollars": cents_to_dollars(ov.summary.total_value_cents),
                    "brokerage_dollars": cents_to_dollars(ov.summary.brokerage_value_cents),
                    "retirement_dollars": cents_to_dollars(ov.summary.retirement_value_cents),
                    "hsa_dollars": cents_to_dollars(ov.summary.hsa_value_cents),
                    "total_vested_dollars": cents_to_dollars(ov.summary.total_vested_cents),
                    "unvested_dollars": cents_to_dollars(ov.summary.unvested_cents),
                    "cost_basis_dollars": cents_to_dollars(ov.summary.total_cost_basis_cents),
                    "unrealized_gain_dollars": cents_to_dollars(ov.summary.total_unrealized_gain_cents),
                    "unrealized_gain_pct": ov.summary.total_unrealized_gain_pct.map(|v| (v * 10.0).round() / 10.0),
                    "ytd_year": ov.summary.ytd_year,
                    "ytd_employee_contributions_dollars": cents_to_dollars(ov.summary.ytd_employee_contributions_cents),
                    "ytd_employer_match_dollars": cents_to_dollars(ov.summary.ytd_employer_contributions_cents),
                    "ytd_dividends_dollars": cents_to_dollars(ov.summary.ytd_dividends_cents),
                    "ytd_gain_loss_dollars": cents_to_dollars(ov.summary.ytd_gain_loss_cents),
                    "est_annual_dividend_income_dollars": cents_to_dollars(ov.summary.est_annual_dividend_income_cents),
                    "portfolio_yield_pct": ov.summary.portfolio_yield_pct.map(|v| (v * 100.0).round() / 100.0)
                },
                "accounts": accounts_json,
                "asset_allocation": ov.asset_allocation.iter().map(|b| json!({
                    "asset_class": b.label,
                    "value_dollars": cents_to_dollars(b.value_cents),
                    "pct": (b.pct * 10.0).round() / 10.0
                })).collect::<Vec<_>>(),
                "tax_bucket_allocation": ov.tax_bucket_allocation.iter().map(|b| json!({
                    "bucket": b.label,
                    "value_dollars": cents_to_dollars(b.value_cents),
                    "pct": (b.pct * 10.0).round() / 10.0
                })).collect::<Vec<_>>(),
                "top_holdings": top_holdings_json,
                "projection_profile": {
                    "current_age": ov.projection_settings.current_age,
                    "retirement_age": ov.projection_settings.retirement_age,
                    "expected_return_pct": ov.projection_settings.expected_return_bps as f64 / 100.0,
                    "inflation_pct": ov.projection_settings.inflation_bps as f64 / 100.0,
                    "employee_401k_mode": ov.projection_settings.employee_401k_mode,
                    "employee_401k_pct": ov.projection_settings.employee_401k_bps as f64 / 100.0,
                    "employer_match_mode": ov.projection_settings.employer_match_mode,
                    "employer_match_rate_pct": ov.projection_settings.employer_match_rate_bps as f64 / 100.0,
                    "employer_match_cap_pct": ov.projection_settings.employer_match_cap_bps as f64 / 100.0,
                    "ira_monthly_dollars": cents_to_dollars(ov.projection_settings.ira_monthly_cents),
                    "brokerage_monthly_dollars": cents_to_dollars(ov.projection_settings.brokerage_monthly_cents),
                    "extra_monthly_dollars": cents_to_dollars(ov.projection_settings.extra_monthly_cents)
                }
            });

            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "get_taxes" => {
            let year_filter = args["year"].as_i64();
            let ov = compute_taxes_overview(pool).await?;

            let returns_json: Vec<Value> = ov
                .returns
                .iter()
                .filter(|r| year_filter.is_none_or(|yf| r.record.tax_year == yf))
                .map(|view| {
                    let r = &view.record;
                    json!({
                        "tax_year": r.tax_year,
                        "filing_status": r.filing_status,
                        "total_income_dollars": cents_to_dollars(r.total_income_cents),
                        "agi_dollars": cents_to_dollars(r.agi_cents),
                        "deduction_type": r.deduction_type,
                        "deduction_dollars": cents_to_dollars(r.deduction_cents),
                        "taxable_income_dollars": cents_to_dollars(r.taxable_income_cents),
                        "total_fed_tax_dollars": cents_to_dollars(r.total_tax_cents),
                        "total_payments_dollars": cents_to_dollars(r.total_payments_cents),
                        "refund_dollars": cents_to_dollars(r.refund_cents),
                        "amount_owed_dollars": cents_to_dollars(r.amount_owed_cents),
                        "state_tax_dollars": cents_to_dollars(r.state_tax_cents),
                        "effective_fed_tax_rate_pct": (view.effective_tax_rate_pct * 10.0).round() / 10.0
                    })
                })
                .collect();

            // NOTE: employee_name is intentionally omitted (sanitized!)
            let w2s_json: Vec<Value> = ov
                .w2s
                .iter()
                .filter(|w| year_filter.is_none_or(|yf| w.tax_year == yf))
                .map(|w| {
                    json!({
                        "tax_year": w.tax_year,
                        "employer": sanitize_text_pii(&w.employer),
                        "state_code": w.state_code,
                        "box1_wages_dollars": cents_to_dollars(w.box1_wages_cents),
                        "box2_fed_tax_dollars": cents_to_dollars(w.box2_fed_tax_cents),
                        "box4_ss_tax_dollars": cents_to_dollars(w.box4_ss_tax_cents),
                        "box6_medicare_tax_dollars": cents_to_dollars(w.box6_medicare_tax_cents),
                        "box12_401k_trad_dollars": cents_to_dollars(w.box12_401k_trad_cents),
                        "box12_401k_roth_dollars": cents_to_dollars(w.box12_401k_roth_cents),
                        "box12_hsa_dollars": cents_to_dollars(w.box12_hsa_cents),
                        "box17_state_tax_dollars": cents_to_dollars(w.box17_state_tax_cents)
                    })
                })
                .collect();

            let reconciliation_json: Vec<Value> = ov
                .reconciliation
                .iter()
                .filter(|rec| year_filter.is_none_or(|yf| rec.tax_year == yf))
                .map(|rec| {
                    let effective_401k = if rec.w2_401k_total_cents > 0 {
                        rec.w2_401k_total_cents
                    } else {
                        rec.paystub_401k_cents
                    };
                    let effective_hsa = if rec.w2_hsa_cents > 0 {
                        rec.w2_hsa_cents
                    } else {
                        rec.paystub_hsa_cents
                    };
                    json!({
                        "tax_year": rec.tax_year,
                        "w2_count": rec.w2_count,
                        "w2_wages_dollars": cents_to_dollars(rec.w2_wages_cents),
                        "w2_fed_withheld_dollars": cents_to_dollars(rec.w2_fed_withheld_cents),
                        "paystub_count": rec.paystub_count,
                        "paystub_gross_dollars": cents_to_dollars(rec.paystub_gross_cents),
                        "paystub_fed_withheld_dollars": cents_to_dollars(rec.paystub_fed_withheld_cents),
                        "k401_contributed_dollars": cents_to_dollars(effective_401k),
                        "irs_401k_limit_dollars": cents_to_dollars(rec.irs_401k_limit_cents),
                        "k401_remaining_room_dollars": cents_to_dollars((rec.irs_401k_limit_cents - effective_401k).max(0)),
                        "hsa_contributed_dollars": cents_to_dollars(effective_hsa),
                        "irs_hsa_self_limit_dollars": cents_to_dollars(rec.irs_hsa_self_limit_cents),
                        "irs_hsa_family_limit_dollars": cents_to_dollars(rec.irs_hsa_family_limit_cents),
                        "mortgage_ytd_interest_dollars": cents_to_dollars(rec.mortgage_ytd_interest_cents)
                    })
                })
                .collect();

            Ok(ToolExecutionOutcome {
                result: json!({
                    "tax_returns_1040": returns_json,
                    "w2_forms": w2s_json,
                    "yearly_reconciliation": reconciliation_json
                }),
                navigation: None,
            })
        }

        "get_rules_and_budgets" => {
            let categories = sqlx::query_as::<_, Category>(
                "SELECT * FROM categories ORDER BY sort_order ASC, name ASC",
            )
            .fetch_all(pool)
            .await?;
            let rules = sqlx::query_as::<_, CategorizationRule>(
                "SELECT * FROM categorization_rules ORDER BY priority ASC",
            )
            .fetch_all(pool)
            .await?;
            let (uncat_count, uncat_outflow): (i64, i64) = sqlx::query_as(
                r#"
                SELECT
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN t.amount_cents < 0 AND t.is_transfer = 0 THEN -t.amount_cents ELSE 0 END), 0)
                FROM transactions t
                LEFT JOIN categories c ON c.id = t.category_id
                WHERE t.category_id IS NULL OR c.name = 'Uncategorized'
                "#,
            )
            .fetch_one(pool)
            .await?;
            let doc_counts: Vec<(String, i64)> =
                sqlx::query_as("SELECT status, COUNT(*) FROM documents GROUP BY status")
                    .fetch_all(pool)
                    .await?;

            let total_monthly_budget: i64 = categories
                .iter()
                .filter_map(|c| c.monthly_budget_cents)
                .sum();

            let result = json!({
                "total_monthly_budget_dollars": cents_to_dollars(total_monthly_budget),
                "uncategorized_tx_count": uncat_count,
                "uncategorized_spending_dollars": cents_to_dollars(uncat_outflow),
                "active_rule_count": rules.iter().filter(|r| r.is_active == 1).count(),
                "total_rule_count": rules.len(),
                "categories": categories.into_iter().map(|c| json!({
                    "name": sanitize_text_pii(&c.name),
                    "kind": c.kind,
                    "monthly_budget_dollars": c.monthly_budget_cents.map(cents_to_dollars)
                })).collect::<Vec<_>>(),
                "documents_by_status": doc_counts.into_iter().collect::<std::collections::HashMap<_, _>>()
            });
            Ok(ToolExecutionOutcome {
                result,
                navigation: None,
            })
        }

        "navigate_ui" => {
            let (action, primary) = build_validated_navigation(pool, args).await?;
            Ok(ToolExecutionOutcome {
                result: json!({
                    "ok": true,
                    "primary": primary,
                    "action": action
                }),
                navigation: Some((action, primary)),
            })
        }

        other => Ok(ToolExecutionOutcome {
            result: json!({ "error": format!("Unknown read-only tool '{other}'") }),
            navigation: None,
        }),
    }
}

async fn run_query_transactions(pool: &SqlitePool, args: &Value) -> AppResult<Value> {
    let category_id = if let Some(cat) = args["category"].as_str() {
        resolve_category_id(pool, cat).await?
    } else {
        None
    };
    let uncategorized_only = category_id.as_deref() == Some("__uncategorized__");
    let exact_cat_id = if uncategorized_only {
        None
    } else {
        category_id.clone()
    };

    let account_id = if let Some(acct) = args["account"].as_str() {
        resolve_account_id(pool, acct).await?
    } else {
        None
    };

    let month = args["month"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let from_date = args["from_date"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let to_date = args["to_date"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let include_transfers = args["include_transfers"].as_bool().unwrap_or(false);
    let direction_code: i32 = match args["direction"]
        .as_str()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("expense") | Some("outflow") => -1,
        Some("income") | Some("inflow") => 1,
        _ => 0,
    };
    let merchant_like = args["merchant"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let search_like = args["search"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let min_cents = args["min_amount_dollars"]
        .as_f64()
        .map(|d| (d.abs() * 100.0).round() as i64);
    let max_cents = args["max_amount_dollars"]
        .as_f64()
        .map(|d| (d.abs() * 100.0).round() as i64);
    let sort_order = match args["sort_by"].as_str().unwrap_or("date_desc") {
        "date_asc" => "t.tx_date ASC, t.created_at ASC",
        "amount_desc" => "ABS(t.amount_cents) DESC, t.tx_date DESC",
        "amount_asc" => "ABS(t.amount_cents) ASC, t.tx_date DESC",
        _ => "t.tx_date DESC, t.created_at DESC",
    };
    let limit = args["limit"].as_i64().unwrap_or(20).clamp(1, 40);

    let where_clause = r#"
        WHERE t.is_excluded = 0
          AND (?1 IS NULL OR t.account_id = ?1)
          AND (?2 = 0 OR t.category_id IS NULL)
          AND (?3 IS NULL OR t.category_id = ?3)
          AND (?4 IS NULL OR substr(t.tx_date, 1, 7) = ?4)
          AND (?5 IS NULL OR t.tx_date >= ?5)
          AND (?6 IS NULL OR t.tx_date <= ?6)
          AND (?7 = 1 OR t.is_transfer = 0)
          AND (?8 = 0 OR (?8 < 0 AND t.amount_cents < 0) OR (?8 > 0 AND t.amount_cents > 0))
          AND (?9 IS NULL OR t.merchant LIKE ?9)
          AND (?10 IS NULL OR t.merchant LIKE ?10 OR t.raw_description LIKE ?10 OR t.notes LIKE ?10)
          AND (?11 IS NULL OR ABS(t.amount_cents) >= ?11)
          AND (?12 IS NULL OR ABS(t.amount_cents) <= ?12)
    "#;

    let totals_sql = format!(
        r#"
        SELECT
            COUNT(*),
            COALESCE(SUM(CASE WHEN t.amount_cents > 0 THEN t.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN t.amount_cents < 0 THEN -t.amount_cents ELSE 0 END), 0)
        FROM transactions t
        {where_clause}
        "#
    );
    let (count, inflow_cents, outflow_cents): (i64, i64, i64) = sqlx::query_as(&totals_sql)
        .bind(&account_id)
        .bind(if uncategorized_only { 1 } else { 0 })
        .bind(&exact_cat_id)
        .bind(month)
        .bind(from_date)
        .bind(to_date)
        .bind(if include_transfers { 1 } else { 0 })
        .bind(direction_code)
        .bind(&merchant_like)
        .bind(&search_like)
        .bind(min_cents)
        .bind(max_cents)
        .fetch_one(pool)
        .await?;

    let rows_sql = format!(
        r#"
        SELECT
            t.id, t.tx_date, t.merchant, t.amount_cents,
            COALESCE(c.name, 'Uncategorized') AS category_name,
            a.name AS account_name,
            t.is_transfer, t.notes
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        LEFT JOIN categories c ON c.id = t.category_id
        {where_clause}
        ORDER BY {sort_order}
        LIMIT ?13
        "#
    );

    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, String, String, i64, String, String, i64, String)> =
        sqlx::query_as(&rows_sql)
            .bind(&account_id)
            .bind(if uncategorized_only { 1 } else { 0 })
            .bind(&exact_cat_id)
            .bind(month)
            .bind(from_date)
            .bind(to_date)
            .bind(if include_transfers { 1 } else { 0 })
            .bind(direction_code)
            .bind(&merchant_like)
            .bind(&search_like)
            .bind(min_cents)
            .bind(max_cents)
            .bind(limit)
            .fetch_all(pool)
            .await?;

    Ok(json!({
        "matching_count": count,
        "total_inflow_dollars": cents_to_dollars(inflow_cents),
        "total_outflow_dollars": cents_to_dollars(outflow_cents),
        "net_dollars": cents_to_dollars(inflow_cents - outflow_cents),
        "returned_rows": rows.len(),
        "transactions": rows.into_iter().map(|(id, date, merchant, amt, cat, acct, is_tr, notes)| json!({
            "id": id,
            "date": date,
            "merchant": sanitize_text_pii(&merchant),
            "amount_dollars": cents_to_dollars(amt),
            "category": sanitize_text_pii(&cat),
            "account": sanitize_text_pii(&acct),
            "is_transfer": is_tr == 1,
            "notes": sanitize_text_pii(&notes)
        })).collect::<Vec<_>>()
    }))
}

async fn run_aggregate_transactions(pool: &SqlitePool, args: &Value) -> AppResult<Value> {
    let group_by = args["group_by"].as_str().unwrap_or("month");
    let category_id = if let Some(cat) = args["category"].as_str() {
        resolve_category_id(pool, cat).await?
    } else {
        None
    };
    let uncategorized_only = category_id.as_deref() == Some("__uncategorized__");
    let exact_cat_id = if uncategorized_only {
        None
    } else {
        category_id
    };
    let account_id = if let Some(acct) = args["account"].as_str() {
        resolve_account_id(pool, acct).await?
    } else {
        None
    };
    let from_date = args["from_date"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let to_date = args["to_date"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let include_transfers = args["include_transfers"].as_bool().unwrap_or(false);
    let direction_code: i32 = match args["direction"]
        .as_str()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("expense") | Some("outflow") => -1,
        Some("income") | Some("inflow") => 1,
        _ => 0,
    };
    let merchant_like = args["merchant"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let search_like = args["search"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let limit = args["limit"].as_i64().unwrap_or(24).clamp(1, 60);

    let (group_expr, order_expr) = match group_by {
        "month" => ("substr(t.tx_date, 1, 7)", "grp ASC"),
        "year" => ("substr(t.tx_date, 1, 4)", "grp ASC"),
        "category" => (
            "COALESCE(c.name, 'Uncategorized')",
            "outflow_cents DESC, inflow_cents DESC",
        ),
        "merchant" => ("t.merchant", "outflow_cents DESC, inflow_cents DESC"),
        "account" => ("a.name", "outflow_cents DESC, inflow_cents DESC"),
        _ => ("substr(t.tx_date, 1, 7)", "grp ASC"),
    };

    let sql = format!(
        r#"
        SELECT
            {group_expr} AS grp,
            COUNT(*) AS cnt,
            COALESCE(SUM(CASE WHEN t.amount_cents < 0 THEN -t.amount_cents ELSE 0 END), 0) AS outflow_cents,
            COALESCE(SUM(CASE WHEN t.amount_cents > 0 THEN t.amount_cents ELSE 0 END), 0) AS inflow_cents
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        LEFT JOIN categories c ON c.id = t.category_id
        WHERE t.is_excluded = 0
          AND (?1 IS NULL OR t.account_id = ?1)
          AND (?2 = 0 OR t.category_id IS NULL)
          AND (?3 IS NULL OR t.category_id = ?3)
          AND (?4 IS NULL OR t.tx_date >= ?4)
          AND (?5 IS NULL OR t.tx_date <= ?5)
          AND (?6 = 1 OR t.is_transfer = 0)
          AND (?7 = 0 OR (?7 < 0 AND t.amount_cents < 0) OR (?7 > 0 AND t.amount_cents > 0))
          AND (?8 IS NULL OR t.merchant LIKE ?8)
          AND (?9 IS NULL OR t.merchant LIKE ?9 OR t.raw_description LIKE ?9 OR t.notes LIKE ?9)
        GROUP BY {group_expr}
        ORDER BY {order_expr}
        LIMIT ?10
        "#
    );

    let rows: Vec<(String, i64, i64, i64)> = sqlx::query_as(&sql)
        .bind(&account_id)
        .bind(if uncategorized_only { 1 } else { 0 })
        .bind(&exact_cat_id)
        .bind(from_date)
        .bind(to_date)
        .bind(if include_transfers { 1 } else { 0 })
        .bind(direction_code)
        .bind(&merchant_like)
        .bind(&search_like)
        .bind(limit)
        .fetch_all(pool)
        .await?;

    let grand_outflow: i64 = rows.iter().map(|r| r.2).sum();
    let grand_inflow: i64 = rows.iter().map(|r| r.3).sum();
    let total_tx: i64 = rows.iter().map(|r| r.1).sum();

    Ok(json!({
        "group_by": group_by,
        "group_count": rows.len(),
        "total_transactions": total_tx,
        "total_outflow_dollars": cents_to_dollars(grand_outflow),
        "total_inflow_dollars": cents_to_dollars(grand_inflow),
        "groups": rows.into_iter().map(|(grp, cnt, out_c, in_c)| json!({
            "key": sanitize_text_pii(&grp),
            "tx_count": cnt,
            "spending_dollars": cents_to_dollars(out_c),
            "inflow_dollars": cents_to_dollars(in_c),
            "net_dollars": cents_to_dollars(in_c - out_c)
        })).collect::<Vec<_>>()
    }))
}

