use std::collections::BTreeSet;

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::models::{MortgageStatement, Paystub, TaxReturn, W2Form};
use crate::error::AppResult;

#[derive(Debug, Clone, Serialize)]
pub struct MortgageOverview {
    pub statements: Vec<MortgageStatement>,
    pub latest: Option<MortgageStatement>,
    pub principal_share_pct: f64,
    pub interest_share_pct: f64,
}

pub fn mortgage_pi_shares(stmt: &MortgageStatement) -> (f64, f64) {
    let pi = stmt.principal_due_cents + stmt.interest_due_cents;
    if pi > 0 {
        (
            (stmt.principal_due_cents as f64 / pi as f64) * 100.0,
            (stmt.interest_due_cents as f64 / pi as f64) * 100.0,
        )
    } else {
        (0.0, 0.0)
    }
}

pub async fn compute_mortgage_overview(
    pool: &SqlitePool,
    limit: Option<i64>,
) -> AppResult<MortgageOverview> {
    let statements = if let Some(lim) = limit {
        sqlx::query_as::<_, MortgageStatement>(
            "SELECT * FROM mortgage_statements ORDER BY statement_date DESC, created_at DESC LIMIT ?1",
        )
        .bind(lim)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, MortgageStatement>(
            "SELECT * FROM mortgage_statements ORDER BY statement_date DESC, created_at DESC",
        )
        .fetch_all(pool)
        .await?
    };

    let latest = statements.first().cloned();
    let (principal_share_pct, interest_share_pct) = latest
        .as_ref()
        .map(mortgage_pi_shares)
        .unwrap_or((0.0, 0.0));

    Ok(MortgageOverview {
        statements,
        latest,
        principal_share_pct,
        interest_share_pct,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct PaystubYtdSummary {
    pub year: i32,
    pub paystub_count: i64,
    pub gross_pay_cents: i64,
    pub net_pay_cents: i64,
    pub total_taxes_cents: i64,
    pub federal_tax_cents: i64,
    pub state_tax_cents: i64,
    pub fica_tax_cents: i64,
    pub medicare_tax_cents: i64,
    pub retirement_401k_cents: i64,
    pub hsa_cents: i64,
    pub health_insurance_cents: i64,
    pub other_pretax_cents: i64,
    pub post_tax_deductions_cents: i64,
    pub employer_match_cents: i64,
    pub effective_tax_rate_pct: f64,
    pub take_home_rate_pct: f64,
}

pub fn summarize_paystubs<'a>(
    year: i32,
    rows: impl IntoIterator<Item = &'a Paystub>,
) -> PaystubYtdSummary {
    let mut count = 0i64;
    let mut gross = 0i64;
    let mut net = 0i64;
    let mut fed = 0i64;
    let mut state_t = 0i64;
    let mut fica = 0i64;
    let mut med = 0i64;
    let mut k401 = 0i64;
    let mut hsa = 0i64;
    let mut health = 0i64;
    let mut other_pre = 0i64;
    let mut post_tax = 0i64;
    let mut match_er = 0i64;

    for r in rows {
        count += 1;
        gross += r.gross_pay_cents;
        net += r.net_pay_cents;
        fed += r.federal_tax_cents;
        state_t += r.state_tax_cents;
        fica += r.fica_tax_cents;
        med += r.medicare_tax_cents;
        k401 += r.retirement_401k_cents;
        hsa += r.hsa_cents;
        health += r.health_insurance_cents;
        other_pre += r.other_pretax_cents;
        post_tax += r.post_tax_deductions_cents;
        match_er += r.employer_match_cents;
    }

    let total_taxes = fed + state_t + fica + med;
    let effective_tax_rate_pct = if gross > 0 {
        (total_taxes as f64 / gross as f64) * 100.0
    } else {
        0.0
    };
    let take_home_rate_pct = if gross > 0 {
        (net as f64 / gross as f64) * 100.0
    } else {
        0.0
    };

    PaystubYtdSummary {
        year,
        paystub_count: count,
        gross_pay_cents: gross,
        net_pay_cents: net,
        total_taxes_cents: total_taxes,
        federal_tax_cents: fed,
        state_tax_cents: state_t,
        fica_tax_cents: fica,
        medicare_tax_cents: med,
        retirement_401k_cents: k401,
        hsa_cents: hsa,
        health_insurance_cents: health,
        other_pretax_cents: other_pre,
        post_tax_deductions_cents: post_tax,
        employer_match_cents: match_er,
        effective_tax_rate_pct,
        take_home_rate_pct,
    }
}

pub async fn compute_paystub_ytd_summary(
    pool: &SqlitePool,
    year: i32,
) -> AppResult<PaystubYtdSummary> {
    let year_str = format!("{year:04}");
    let rows = sqlx::query_as::<_, Paystub>(
        "SELECT * FROM paystubs WHERE substr(pay_date, 1, 4) = ?1 ORDER BY pay_date ASC",
    )
    .bind(&year_str)
    .fetch_all(pool)
    .await?;

    Ok(summarize_paystubs(year, rows.iter()))
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxReturnView {
    #[serde(flatten)]
    pub record: TaxReturn,
    pub effective_tax_rate_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct YearlyTaxReconciliation {
    pub tax_year: i64,
    pub w2_count: usize,
    pub w2_wages_cents: i64,
    pub w2_fed_withheld_cents: i64,
    pub w2_401k_total_cents: i64,
    pub w2_hsa_cents: i64,
    pub paystub_count: usize,
    pub paystub_gross_cents: i64,
    pub paystub_fed_withheld_cents: i64,
    pub paystub_401k_cents: i64,
    pub paystub_hsa_cents: i64,
    pub mortgage_ytd_interest_cents: i64,
    /// Annual IRS 401(k) employee deferral limit in cents (2025: $23,500, 2026: $24,500)
    pub irs_401k_limit_cents: i64,
    /// Annual IRS HSA family limit in cents (2025: $8,550, 2026: $8,750)
    pub irs_hsa_family_limit_cents: i64,
    /// Annual IRS HSA self-only limit in cents (2025: $4,300, 2026: $4,400)
    pub irs_hsa_self_limit_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxesOverviewResponse {
    pub returns: Vec<TaxReturnView>,
    pub w2s: Vec<W2Form>,
    pub reconciliation: Vec<YearlyTaxReconciliation>,
    /// Withdrawals out of retirement accounts and HSAs (all years, newest first): each
    /// should come with a 1099-R or 1099-SA and may be taxable.
    pub retirement_withdrawals: Vec<crate::services::analytics::saved::RetirementWithdrawal>,
}

/// Annual IRS employee deferral limits `(401k, HSA family, HSA self-only)` in cents.
pub fn irs_limits_for_year(year: i64) -> (i64, i64, i64) {
    match year {
        ..=2023 => (2_250_000, 775_000, 385_000),
        2024 => (2_300_000, 830_000, 415_000),
        2025 => (2_350_000, 855_000, 430_000),
        _ => (2_450_000, 875_000, 440_000),
    }
}

pub async fn compute_taxes_overview(pool: &SqlitePool) -> AppResult<TaxesOverviewResponse> {
    let raw_returns =
        sqlx::query_as::<_, TaxReturn>("SELECT * FROM tax_returns ORDER BY tax_year DESC")
            .fetch_all(pool)
            .await?;

    let w2s = sqlx::query_as::<_, W2Form>(
        "SELECT * FROM w2_forms ORDER BY tax_year DESC, employer ASC",
    )
    .fetch_all(pool)
    .await?;

    let paystubs = sqlx::query_as::<_, Paystub>("SELECT * FROM paystubs ORDER BY pay_date DESC")
        .fetch_all(pool)
        .await?;

    let mortgages = sqlx::query_as::<_, MortgageStatement>(
        "SELECT * FROM mortgage_statements ORDER BY statement_date DESC",
    )
    .fetch_all(pool)
    .await?;

    let mut years = BTreeSet::new();
    years.insert(crate::date_util::current_year() as i64);
    for r in &raw_returns {
        years.insert(r.tax_year);
    }
    for w in &w2s {
        years.insert(w.tax_year);
    }
    for p in &paystubs {
        if let Ok(y) = p.pay_date.chars().take(4).collect::<String>().parse::<i64>() {
            years.insert(y);
        }
    }
    for m in &mortgages {
        if let Ok(y) = m
            .statement_date
            .chars()
            .take(4)
            .collect::<String>()
            .parse::<i64>()
        {
            years.insert(y);
        }
    }

    let returns = raw_returns
        .into_iter()
        .map(|record| {
            let eff = if record.agi_cents > 0 {
                (record.total_tax_cents as f64 / record.agi_cents as f64) * 100.0
            } else {
                0.0
            };
            TaxReturnView {
                record,
                effective_tax_rate_pct: eff,
            }
        })
        .collect();

    let mut reconciliation = Vec::new();
    for year in years.into_iter().rev() {
        let y_str = format!("{year:04}");
        let y_w2s: Vec<&W2Form> = w2s.iter().filter(|w| w.tax_year == year).collect();
        let y_ps: Vec<&Paystub> = paystubs
            .iter()
            .filter(|p| p.pay_date.starts_with(&y_str))
            .collect();
        let max_mort_int = mortgages
            .iter()
            .filter(|m| m.statement_date.starts_with(&y_str))
            .map(|m| m.ytd_interest_cents)
            .max()
            .unwrap_or(0);

        let (lim_401k, lim_hsa_fam, lim_hsa_self) = irs_limits_for_year(year);
        reconciliation.push(YearlyTaxReconciliation {
            tax_year: year,
            w2_count: y_w2s.len(),
            w2_wages_cents: y_w2s.iter().map(|w| w.box1_wages_cents).sum(),
            w2_fed_withheld_cents: y_w2s.iter().map(|w| w.box2_fed_tax_cents).sum(),
            w2_401k_total_cents: y_w2s
                .iter()
                .map(|w| w.box12_401k_trad_cents + w.box12_401k_roth_cents)
                .sum(),
            w2_hsa_cents: y_w2s.iter().map(|w| w.box12_hsa_cents).sum(),
            paystub_count: y_ps.len(),
            paystub_gross_cents: y_ps.iter().map(|p| p.gross_pay_cents).sum(),
            paystub_fed_withheld_cents: y_ps.iter().map(|p| p.federal_tax_cents).sum(),
            paystub_401k_cents: y_ps.iter().map(|p| p.retirement_401k_cents).sum(),
            paystub_hsa_cents: y_ps.iter().map(|p| p.hsa_cents).sum(),
            mortgage_ytd_interest_cents: max_mort_int,
            irs_401k_limit_cents: lim_401k,
            irs_hsa_family_limit_cents: lim_hsa_fam,
            irs_hsa_self_limit_cents: lim_hsa_self,
        });
    }

    let retirement_withdrawals =
        crate::services::analytics::saved::retirement_withdrawals(pool, None, None).await?;

    Ok(TaxesOverviewResponse {
        returns,
        w2s,
        reconciliation,
        retirement_withdrawals,
    })
}
