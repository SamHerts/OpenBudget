//! Saved/Invested: money set aside rather than spent.
//!
//! It is the sum of:
//! - **contributions**: `contribution` transfers out of a cash-flow account (checking ->
//!   brokerage, IRA, HSA);
//! - **savings category**: rows in a `savings`-kind category (e.g. *Savings & Investment*)
//!   that are not linked transfers yet;
//! - **mortgage principal**: the principal part of mortgage payments matched to their
//!   statements;
//!
//! - **401(k) payroll deferrals**: the employee 401(k) deduction on each paystub, dated
//!   by pay date;
//! - **employer match**: employer contributions reported on retirement statements, spread
//!   evenly over each statement's period (paystubs don't show the match);
//!
//! minus **withdrawals**: `withdrawal` transfers into a cash-flow account. Withdrawals
//! from retirement accounts and HSAs are also listed as flags, because they may be
//! taxable (and penalized) and come with a 1099-R or 1099-SA.
//!
//! The ledger parts are part of net cash flow (income - spending). Payroll deferrals and
//! the match never reach a cash account, so the savings rate divides by income plus both
//! of them.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

use crate::error::{AppError, AppResult};
use crate::services::analytics::cashflow::{
    CASHFLOW_JOIN, IN_CASH_FLOW_ACCOUNT, IS_SAVINGS, PRINCIPAL_CENTS,
};

/// `app_settings` key for the optional monthly Saved/Invested target, in cents.
pub const MONTHLY_TARGET_KEY: &str = "savings_monthly_target_cents";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SavedParts {
    pub contributions_cents: i64,
    pub savings_category_cents: i64,
    pub mortgage_principal_cents: i64,
    pub withdrawals_cents: i64,
    /// Employee 401(k) deductions from paystubs.
    pub payroll_retirement_cents: i64,
    /// Employer contributions from retirement statements.
    pub employer_match_cents: i64,
}

impl SavedParts {
    pub fn total(&self) -> i64 {
        self.contributions_cents
            + self.savings_category_cents
            + self.mortgage_principal_cents
            + self.payroll_retirement_cents
            + self.employer_match_cents
            - self.withdrawals_cents
    }

    /// Saved money that never passed through a cash account (added to income for the rate).
    pub fn payroll_cents(&self) -> i64 {
        self.payroll_retirement_cents + self.employer_match_cents
    }

    fn add(&mut self, o: &SavedParts) {
        self.contributions_cents += o.contributions_cents;
        self.savings_category_cents += o.savings_category_cents;
        self.mortgage_principal_cents += o.mortgage_principal_cents;
        self.withdrawals_cents += o.withdrawals_cents;
        self.payroll_retirement_cents += o.payroll_retirement_cents;
        self.employer_match_cents += o.employer_match_cents;
    }
}

/// Spreads `cents` evenly over the days `[from, to]`, returning the share for each month
/// that falls within `[lo, hi]`. Shares are whole cents and add up to `cents` over the full
/// period.
pub fn prorate_by_month(
    cents: i64,
    from: NaiveDate,
    to: NaiveDate,
    lo: Option<NaiveDate>,
    hi: Option<NaiveDate>,
) -> Vec<(String, i64)> {
    if to < from || cents == 0 {
        return Vec::new();
    }
    let total_days = (to - from).num_days() + 1;
    let mut out = Vec::new();
    let mut allocated = 0i64;
    let mut days_before = 0i64;
    let mut seg_start = from;
    while seg_start <= to {
        let next_month = if seg_start.month() == 12 {
            NaiveDate::from_ymd_opt(seg_start.year() + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(seg_start.year(), seg_start.month() + 1, 1)
        }
        .expect("valid month start");
        let seg_end = (next_month - chrono::Duration::days(1)).min(to);
        // Cumulative rounding keeps the shares summing to exactly `cents`.
        let days_through = days_before + (seg_end - seg_start).num_days() + 1;
        let through = cents * days_through / total_days;
        let share_full = through - allocated;
        allocated = through;
        days_before = days_through;

        // Only the part of this month inside [lo, hi].
        let in_start = lo.map_or(seg_start, |l| l.max(seg_start));
        let in_end = hi.map_or(seg_end, |h| h.min(seg_end));
        if in_start <= in_end {
            let seg_days = (seg_end - seg_start).num_days() + 1;
            let in_days = (in_end - in_start).num_days() + 1;
            let share = if in_days == seg_days { share_full } else { share_full * in_days / seg_days };
            if share != 0 {
                out.push((seg_start.format("%Y-%m").to_string(), share));
            }
        }
        seg_start = next_month;
    }
    out
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct RetirementWithdrawal {
    pub transfer_id: String,
    pub transfer_date: String,
    pub from_account_id: String,
    pub from_account_name: String,
    pub from_account_type: String,
    pub to_account_name: String,
    pub amount_cents: i64,
    /// Tax form to expect: `1099-R` (retirement) or `1099-SA` (HSA).
    #[sqlx(default)]
    pub tax_form: String,
    #[sqlx(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SavedInvestedSummary {
    pub total_cents: i64,
    #[serde(flatten)]
    pub parts: SavedParts,
    /// Saved/Invested as a share of income plus payroll retirement money (deferrals and
    /// the match never reach a cash account, so they are added to the base too).
    pub rate_pct: f64,
    /// The base `rate_pct` divides by: income + payroll deferrals + employer match.
    pub rate_base_cents: i64,
    pub avg_monthly_cents: i64,
    pub monthly_target_cents: Option<i64>,
    /// The monthly target scaled to the selected period (like category budgets).
    pub target_cents: Option<i64>,
    pub retirement_withdrawals: Vec<RetirementWithdrawal>,
}

/// Saved/Invested parts per month (`YYYY-MM`), optionally limited to dates in
/// `[start, end]` (inclusive, `YYYY-MM-DD`).
pub async fn saved_by_month(
    pool: &SqlitePool,
    start: Option<&str>,
    end: Option<&str>,
) -> AppResult<BTreeMap<String, SavedParts>> {
    let mut out: BTreeMap<String, SavedParts> = BTreeMap::new();

    let ledger: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
        r#"
        SELECT
            substr(t.tx_date, 1, 7) AS ym,
            COALESCE(SUM(CASE WHEN {IS_SAVINGS} THEN -t.amount_cents ELSE 0 END), 0),
            COALESCE(SUM({PRINCIPAL_CENTS}), 0)
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
          AND (?1 IS NULL OR t.tx_date >= ?1)
          AND (?2 IS NULL OR t.tx_date <= ?2)
          AND ({IS_SAVINGS} OR mps.transaction_id IS NOT NULL)
        GROUP BY ym
        "#
    ))
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;
    for (ym, savings, principal) in ledger {
        let e = out.entry(ym).or_default();
        e.savings_category_cents += savings;
        e.mortgage_principal_cents += principal;
    }

    // Transfers that cross the cash-flow boundary: into investments from a cash-flow
    // account, or back out into one.
    let moves: Vec<(String, i64, i64)> = sqlx::query_as(
        r#"
        SELECT
            substr(tr.transfer_date, 1, 7) AS ym,
            COALESCE(SUM(CASE WHEN tr.kind = 'contribution' AND fa.include_in_cash_flow = 1
                              THEN tr.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN tr.kind = 'withdrawal' AND ta.include_in_cash_flow = 1
                              THEN tr.amount_cents ELSE 0 END), 0)
        FROM transfers tr
        JOIN accounts fa ON fa.id = tr.from_account_id
        JOIN accounts ta ON ta.id = tr.to_account_id
        WHERE tr.kind IN ('contribution', 'withdrawal')
          AND (?1 IS NULL OR tr.transfer_date >= ?1)
          AND (?2 IS NULL OR tr.transfer_date <= ?2)
        GROUP BY ym
        "#,
    )
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;
    for (ym, contributions, withdrawals) in moves {
        let e = out.entry(ym).or_default();
        e.contributions_cents += contributions;
        e.withdrawals_cents += withdrawals;
    }

    // Employee 401(k) deferrals, by pay date.
    let payroll: Vec<(String, i64)> = sqlx::query_as(
        r#"
        SELECT substr(pay_date, 1, 7) AS ym, COALESCE(SUM(retirement_401k_cents), 0)
        FROM paystubs
        WHERE retirement_401k_cents > 0
          AND (?1 IS NULL OR pay_date >= ?1)
          AND (?2 IS NULL OR pay_date <= ?2)
        GROUP BY ym
        "#,
    )
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;
    for (ym, cents) in payroll {
        out.entry(ym).or_default().payroll_retirement_cents += cents;
    }

    // Employer contributions, spread over each statement's period.
    let matches: Vec<(Option<String>, String, i64)> = sqlx::query_as(
        r#"
        SELECT s.period_start, s.statement_date, s.employer_contributions_cents
        FROM investment_statements s
        JOIN accounts a ON a.id = s.account_id
        WHERE s.employer_contributions_cents > 0
          AND a.account_type IN ('retirement', 'hsa')
        "#,
    )
    .fetch_all(pool)
    .await?;
    let parse = |s: &str| NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok();
    let (lo, hi) = (start.and_then(parse), end.and_then(parse));
    for (period_start, statement_date, cents) in matches {
        let Some(to) = parse(&statement_date) else { continue };
        let from = period_start.as_deref().and_then(parse).filter(|f| *f <= to).unwrap_or(to);
        for (ym, share) in prorate_by_month(cents, from, to, lo, hi) {
            out.entry(ym).or_default().employer_match_cents += share;
        }
    }

    out.retain(|_, p| *p != SavedParts::default());
    Ok(out)
}

pub fn sum_parts<'a>(parts: impl IntoIterator<Item = &'a SavedParts>) -> SavedParts {
    let mut total = SavedParts::default();
    for p in parts {
        total.add(p);
    }
    total
}

/// Withdrawals out of retirement accounts and HSAs dated in `[start, end]`, newest first.
pub async fn retirement_withdrawals(
    pool: &SqlitePool,
    start: Option<&str>,
    end: Option<&str>,
) -> AppResult<Vec<RetirementWithdrawal>> {
    let mut rows: Vec<RetirementWithdrawal> = sqlx::query_as(
        r#"
        SELECT tr.id AS transfer_id, tr.transfer_date,
               fa.id AS from_account_id, fa.name AS from_account_name,
               fa.account_type AS from_account_type, ta.name AS to_account_name,
               tr.amount_cents
        FROM transfers tr
        JOIN accounts fa ON fa.id = tr.from_account_id
        JOIN accounts ta ON ta.id = tr.to_account_id
        WHERE tr.kind = 'withdrawal'
          AND fa.account_type IN ('retirement', 'hsa')
          AND (?1 IS NULL OR tr.transfer_date >= ?1)
          AND (?2 IS NULL OR tr.transfer_date <= ?2)
        ORDER BY tr.transfer_date DESC, tr.created_at DESC
        "#,
    )
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;
    for r in &mut rows {
        if r.from_account_type == "hsa" {
            r.tax_form = "1099-SA".into();
            r.note = "Tax-free only if spent on qualified medical expenses; otherwise taxable, \
                      with a 20% penalty before age 65."
                .into();
        } else {
            r.tax_form = "1099-R".into();
            r.note = "May be taxable income, with a 10% penalty before age 59½ unless an \
                      exception applies (Roth contributions come out tax-free)."
                .into();
        }
    }
    Ok(rows)
}

pub async fn monthly_target(pool: &SqlitePool) -> AppResult<Option<i64>> {
    Ok(crate::db::get_setting(pool, MONTHLY_TARGET_KEY)
        .await?
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|&v| v > 0))
}

/// Sets the monthly target; `None` or 0 clears it.
pub async fn set_monthly_target(pool: &SqlitePool, cents: Option<i64>) -> AppResult<Option<i64>> {
    match cents {
        Some(c) if c < 0 => {
            return Err(AppError::BadRequest("The savings target cannot be negative".into()));
        }
        Some(c) if c > 0 => crate::db::set_setting(pool, MONTHLY_TARGET_KEY, &c.to_string()).await?,
        _ => {
            sqlx::query("DELETE FROM app_settings WHERE key = ?1")
                .bind(MONTHLY_TARGET_KEY)
                .execute(pool)
                .await?;
        }
    }
    monthly_target(pool).await
}

#[cfg(test)]
mod tests {
    use super::prorate_by_month;
    use chrono::NaiveDate;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn employer_match_spreads_over_the_statement_period() {
        // $357.69 for Q1 2026 (90 days): 31 / 28 / 31 days.
        let q = prorate_by_month(35_769, d("2026-01-01"), d("2026-03-31"), None, None);
        assert_eq!(
            q,
            vec![("2026-01".into(), 12_320), ("2026-02".into(), 11_128), ("2026-03".into(), 12_321)]
        );
        assert_eq!(q.iter().map(|(_, c)| c).sum::<i64>(), 35_769);
        // Limited to February only.
        let feb = prorate_by_month(35_769, d("2026-01-01"), d("2026-03-31"), Some(d("2026-02-01")), Some(d("2026-02-28")));
        assert_eq!(feb, vec![("2026-02".into(), 11_128)]);
        // A single-day statement lands on its date.
        let one = prorate_by_month(500, d("2026-03-31"), d("2026-03-31"), None, None);
        assert_eq!(one, vec![("2026-03".into(), 500)]);
    }
}
