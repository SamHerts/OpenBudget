//! Monthly budget view: budget vs. actual spending per expense category, with rollover.
//!
//! Spending uses the same rule as the Overview (`analytics::cashflow`): outflows minus
//! refunds in cash-flow accounts, transfers and excluded rows left out. A category's
//! monthly spend is clamped at zero so a refund-heavy month never inflates its budget.
//!
//! Rollover: when a category has `rollover_enabled`, each month from
//! `rollover_start_month` up to (not including) the viewed month adds
//! `budget - spent` to a running carry. Without `rollover_carry_negative` the carry
//! never drops below zero (overspending is forgiven); `rollover_cap_cents` limits how
//! much can build up. Budgets are not versioned, so the current monthly budget is used
//! for every month of the carry: that is why the carry starts at an explicit month
//! (set when rollover is turned on) rather than at the start of the ledger.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::date_util::{format_ym, last_day_of_month_date, parse_ym, shift_month_str};
use crate::db::models::Category;
use crate::error::{AppError, AppResult};
use crate::services::analytics::cashflow::{
    CASHFLOW_JOIN, INCOME_CENTS, IN_CASH_FLOW_ACCOUNT, IS_SPENDING, SPENDING_CENTS,
};

/// Months of spend history returned per category (ending at the viewed month).
pub const HISTORY_MONTHS: i32 = 12;
/// Completed months before the viewed month used for the "typical" averages.
const AVERAGE_MONTHS: i32 = 6;

#[derive(Debug, Clone, Copy)]
pub struct RolloverConfig<'a> {
    pub enabled: bool,
    pub start_month: Option<&'a str>,
    pub carry_negative: bool,
    pub cap_cents: Option<i64>,
}

impl<'a> RolloverConfig<'a> {
    pub fn from_category(c: &'a Category) -> Self {
        Self {
            enabled: c.rollover_enabled != 0,
            start_month: c.rollover_start_month.as_deref(),
            carry_negative: c.rollover_carry_negative != 0,
            cap_cents: c.rollover_cap_cents,
        }
    }
}

/// Amount carried into `month` from earlier months. `spent_in` returns the (clamped)
/// spend for a `YYYY-MM` month. Returns 0 when rollover is off, there is no budget, or
/// the carry starts at or after `month`.
pub fn rollover_carry_in(
    budget_cents: Option<i64>,
    cfg: RolloverConfig<'_>,
    month: &str,
    spent_in: impl Fn(&str) -> i64,
) -> i64 {
    let (Some(budget), true, Some(start)) = (budget_cents, cfg.enabled, cfg.start_month) else {
        return 0;
    };
    if parse_ym(start).is_none() || start >= month {
        return 0;
    }
    let mut carry: i64 = 0;
    let mut m = start.to_string();
    // Bounded by the month range; parse_ym caps years at 2200 so this always ends.
    while m.as_str() < month {
        carry += budget - spent_in(&m);
        if !cfg.carry_negative {
            carry = carry.max(0);
        }
        if let Some(cap) = cfg.cap_cents {
            carry = carry.min(cap);
        }
        m = shift_month_str(&m, 1);
    }
    carry
}

fn month_bounds(ym: &str) -> AppResult<(String, String)> {
    let (y, m) = parse_ym(ym)
        .ok_or_else(|| AppError::BadRequest(format!("Invalid month '{ym}'. Expected YYYY-MM.")))?;
    let first = format!("{}-01", format_ym(y, m));
    let last = last_day_of_month_date(y, m).format("%Y-%m-%d").to_string();
    Ok((first, last))
}

/// Per (category_id, YYYY-MM) net spending and row count, months `from..=to`. Spend is
/// clamped at zero. Rows with no category are keyed under `None`.
async fn spend_by_category_month(
    pool: &SqlitePool,
    from_ym: &str,
    to_ym: &str,
) -> AppResult<HashMap<(Option<String>, String), (i64, i64)>> {
    let (start, _) = month_bounds(from_ym)?;
    let (_, end) = month_bounds(to_ym)?;
    let rows: Vec<(Option<String>, String, i64, i64)> = sqlx::query_as(&format!(
        r#"
        SELECT t.category_id, substr(t.tx_date, 1, 7) AS ym,
               COALESCE(SUM({SPENDING_CENTS}), 0), COUNT(*)
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.tx_date >= ?1
          AND t.tx_date <= ?2
          AND {IS_SPENDING}
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        GROUP BY t.category_id, ym
        "#
    ))
    .bind(&start)
    .bind(&end)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(cid, ym, amt, cnt)| ((cid, ym), (amt.max(0), cnt)))
        .collect())
}

async fn expense_categories(pool: &SqlitePool) -> AppResult<Vec<Category>> {
    Ok(sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE kind = 'expense' ORDER BY sort_order ASC, name ASC",
    )
    .fetch_all(pool)
    .await?)
}

/// Rollover carried into `month` for every expense category with rollover on (others
/// are absent from the map). Used by the Overview's single-month budgets.
pub async fn rollover_in_by_category(
    pool: &SqlitePool,
    month: &str,
) -> AppResult<HashMap<String, i64>> {
    let cats = expense_categories(pool).await?;
    let earliest = cats
        .iter()
        .filter(|c| c.rollover_enabled != 0 && c.monthly_budget_cents.is_some())
        .filter_map(|c| c.rollover_start_month.clone())
        .filter(|s| parse_ym(s).is_some() && s.as_str() < month)
        .min();
    let Some(earliest) = earliest else {
        return Ok(HashMap::new());
    };
    let spend = spend_by_category_month(pool, &earliest, &shift_month_str(month, -1)).await?;
    let mut out = HashMap::new();
    for c in &cats {
        let carry = rollover_carry_in(
            c.monthly_budget_cents,
            RolloverConfig::from_category(c),
            month,
            |m| {
                spend
                    .get(&(Some(c.id.clone()), m.to_string()))
                    .map(|v| v.0)
                    .unwrap_or(0)
            },
        );
        if c.rollover_enabled != 0 {
            out.insert(c.id.clone(), carry);
        }
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct BudgetCategoryMonth {
    pub category_id: String,
    pub category_name: String,
    pub color: String,
    /// The category's default monthly budget.
    pub monthly_budget_cents: Option<i64>,
    /// Carried in from earlier months (0 when rollover is off).
    pub rollover_in_cents: i64,
    /// `monthly_budget_cents + rollover_in_cents`, or `None` without a budget.
    pub available_cents: Option<i64>,
    pub spent_cents: i64,
    pub transaction_count: i64,
    pub remaining_cents: Option<i64>,
    /// Average monthly spend over up to 6 completed months before this one.
    pub avg_prior_cents: i64,
    /// Spend per month, aligned with `BudgetMonthResponse::history_months`.
    pub history_cents: Vec<i64>,
    pub rollover_enabled: bool,
    pub rollover_start_month: Option<String>,
    pub rollover_carry_negative: bool,
    pub rollover_cap_cents: Option<i64>,
    pub is_system: bool,
}

#[derive(Debug, Serialize)]
pub struct BudgetMonthResponse {
    pub month: String,
    pub is_current_month: bool,
    pub is_future_month: bool,
    pub days_in_month: u32,
    /// Days of the month that have passed (all of them for past months, 0 for future).
    pub days_elapsed: u32,
    pub history_months: Vec<String>,
    /// Sum of default budgets over budgeted categories.
    pub total_budget_cents: i64,
    /// Sum of available (budget + rollover) over budgeted categories.
    pub total_available_cents: i64,
    pub total_rollover_cents: i64,
    /// Spending in budgeted categories.
    pub budgeted_spent_cents: i64,
    /// Spending in expense categories without a budget.
    pub unbudgeted_spent_cents: i64,
    /// Spending with no category, in `Uncategorized`, or in non-expense categories.
    pub uncategorized_spent_cents: i64,
    pub total_spent_cents: i64,
    pub income_cents: i64,
    pub avg_prior_income_cents: i64,
    pub avg_prior_spent_cents: i64,
    pub categories: Vec<BudgetCategoryMonth>,
}

/// Builds the budget view for `month` (`YYYY-MM`) as of `today`.
pub async fn compute_budget_month(
    pool: &SqlitePool,
    month: &str,
    today: NaiveDate,
) -> AppResult<BudgetMonthResponse> {
    let (y, m) = parse_ym(month)
        .ok_or_else(|| AppError::BadRequest(format!("Invalid month '{month}'. Expected YYYY-MM.")))?;
    let month = format_ym(y, m);
    let current = format_ym(today.year(), today.month());
    let days_in_month = last_day_of_month_date(y, m).day();
    let is_current_month = month == current;
    let is_future_month = month > current;
    let days_elapsed = if is_current_month {
        today.day()
    } else if is_future_month {
        0
    } else {
        days_in_month
    };

    let cats = expense_categories(pool).await?;

    let history_start = shift_month_str(&month, -(HISTORY_MONTHS - 1));
    let history_months: Vec<String> = (0..HISTORY_MONTHS)
        .map(|i| shift_month_str(&history_start, i))
        .collect();

    // Load spend from the earliest month anything needs: the history window or the
    // first rollover start.
    let mut from = history_start.clone();
    for c in &cats {
        if c.rollover_enabled != 0
            && let Some(s) = c.rollover_start_month.as_deref()
            && parse_ym(s).is_some()
            && s < from.as_str()
        {
            from = s.to_string();
        }
    }
    let spend = spend_by_category_month(pool, &from, &month).await?;

    // Months with any ledger activity, so averages ignore months before data existed.
    let avg_from = shift_month_str(&month, -AVERAGE_MONTHS);
    let prior_end = shift_month_str(&month, -1);
    let (avg_start, _) = month_bounds(&avg_from)?;
    let (_, avg_end) = month_bounds(&prior_end)?;
    let prior_rows: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
        r#"
        SELECT substr(t.tx_date, 1, 7) AS ym,
               COALESCE(SUM({INCOME_CENTS}), 0),
               COALESCE(SUM(CASE WHEN {IS_SPENDING} THEN {SPENDING_CENTS} ELSE 0 END), 0)
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.tx_date >= ?1
          AND t.tx_date <= ?2
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        GROUP BY ym
        "#
    ))
    .bind(&avg_start)
    .bind(&avg_end)
    .fetch_all(pool)
    .await?;
    let active_prior: HashSet<String> = prior_rows.iter().map(|r| r.0.clone()).collect();
    let prior_count = active_prior.len().max(1) as i64;
    let avg_prior_income_cents = prior_rows.iter().map(|r| r.1).sum::<i64>() / prior_count;
    let avg_prior_spent_cents = prior_rows.iter().map(|r| r.2.max(0)).sum::<i64>() / prior_count;

    let (month_start, month_end) = month_bounds(&month)?;
    let (income_cents, total_spent_cents): (i64, i64) = sqlx::query_as(&format!(
        r#"
        SELECT COALESCE(SUM({INCOME_CENTS}), 0),
               COALESCE(SUM(CASE WHEN {IS_SPENDING} THEN {SPENDING_CENTS} ELSE 0 END), 0)
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.tx_date >= ?1
          AND t.tx_date <= ?2
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        "#
    ))
    .bind(&month_start)
    .bind(&month_end)
    .fetch_one(pool)
    .await?;
    let total_spent_cents = total_spent_cents.max(0);

    let mut out = BudgetMonthResponse {
        month: month.clone(),
        is_current_month,
        is_future_month,
        days_in_month,
        days_elapsed,
        history_months: history_months.clone(),
        total_budget_cents: 0,
        total_available_cents: 0,
        total_rollover_cents: 0,
        budgeted_spent_cents: 0,
        unbudgeted_spent_cents: 0,
        uncategorized_spent_cents: 0,
        total_spent_cents,
        income_cents,
        avg_prior_income_cents,
        avg_prior_spent_cents,
        categories: Vec::with_capacity(cats.len()),
    };

    let mut listed_spent = 0i64;
    for c in cats {
        if c.name.eq_ignore_ascii_case("Uncategorized") {
            continue;
        }
        let key_spent = |ym: &str| -> i64 {
            spend
                .get(&(Some(c.id.clone()), ym.to_string()))
                .map(|v| v.0)
                .unwrap_or(0)
        };
        let (spent_cents, transaction_count) = spend
            .get(&(Some(c.id.clone()), month.clone()))
            .copied()
            .unwrap_or((0, 0));
        let rollover_in_cents = rollover_carry_in(
            c.monthly_budget_cents,
            RolloverConfig::from_category(&c),
            &month,
            key_spent,
        );
        let available_cents = c.monthly_budget_cents.map(|b| b + rollover_in_cents);
        let history_cents: Vec<i64> = history_months.iter().map(|ym| key_spent(ym)).collect();
        let prior_total: i64 = active_prior.iter().map(|ym| key_spent(ym)).sum();

        listed_spent += spent_cents;
        if let Some(avail) = available_cents {
            out.total_budget_cents += c.monthly_budget_cents.unwrap_or(0);
            out.total_available_cents += avail;
            out.total_rollover_cents += rollover_in_cents;
            out.budgeted_spent_cents += spent_cents;
        } else {
            out.unbudgeted_spent_cents += spent_cents;
        }

        out.categories.push(BudgetCategoryMonth {
            category_id: c.id.clone(),
            category_name: c.name.clone(),
            color: c.color.clone(),
            monthly_budget_cents: c.monthly_budget_cents,
            rollover_in_cents,
            available_cents,
            spent_cents,
            transaction_count,
            remaining_cents: available_cents.map(|a| a - spent_cents),
            avg_prior_cents: prior_total / prior_count,
            history_cents,
            rollover_enabled: c.rollover_enabled != 0,
            rollover_start_month: c.rollover_start_month.clone(),
            rollover_carry_negative: c.rollover_carry_negative != 0,
            rollover_cap_cents: c.rollover_cap_cents,
            is_system: c.is_system != 0,
        });
    }
    out.uncategorized_spent_cents = (total_spent_cents - listed_spent).max(0);

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(start: &str, carry_negative: bool, cap: Option<i64>) -> RolloverConfig<'_> {
        RolloverConfig {
            enabled: true,
            start_month: Some(start),
            carry_negative,
            cap_cents: cap,
        }
    }

    fn spend(map: &[(&str, i64)]) -> impl Fn(&str) -> i64 {
        let m: HashMap<String, i64> = map.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        move |ym: &str| m.get(ym).copied().unwrap_or(0)
    }

    #[test]
    fn carry_accumulates_unspent_budget_from_start_month() {
        let s = spend(&[("2026-01", 300), ("2026-02", 450), ("2026-03", 999)]);
        // Jan +200, Feb +50; March is the viewed month and is not included.
        assert_eq!(rollover_carry_in(Some(500), cfg("2026-01", false, None), "2026-03", &s), 250);
        // The start month itself carries nothing in.
        assert_eq!(rollover_carry_in(Some(500), cfg("2026-03", false, None), "2026-03", &s), 0);
    }

    #[test]
    fn overspending_is_forgiven_unless_carry_negative() {
        let s = spend(&[("2026-01", 800), ("2026-02", 400)]);
        // Jan -300 floored to 0, then Feb +100.
        assert_eq!(rollover_carry_in(Some(500), cfg("2026-01", false, None), "2026-03", &s), 100);
        // Jan -300, Feb +100 → -200.
        assert_eq!(rollover_carry_in(Some(500), cfg("2026-01", true, None), "2026-03", &s), -200);
    }

    #[test]
    fn cap_limits_positive_carry() {
        let s = spend(&[]);
        assert_eq!(rollover_carry_in(Some(500), cfg("2026-01", false, Some(700)), "2026-06", &s), 700);
    }

    #[test]
    fn no_carry_without_budget_or_when_disabled() {
        let s = spend(&[]);
        assert_eq!(rollover_carry_in(None, cfg("2026-01", false, None), "2026-06", &s), 0);
        let mut off = cfg("2026-01", false, None);
        off.enabled = false;
        assert_eq!(rollover_carry_in(Some(500), off, "2026-06", &s), 0);
        let no_start = RolloverConfig { start_month: None, ..cfg("2026-01", false, None) };
        assert_eq!(rollover_carry_in(Some(500), no_start, "2026-06", &s), 0);
    }
}
