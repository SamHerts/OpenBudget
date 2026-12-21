//! Balance reconciliation: explains how an account's balance moved between snapshots.
//!
//! Between two consecutive balance snapshots the change in an account's value is split into
//! - **transfers**: money moved to or from the user's other accounts (transfer-flagged
//!   transactions in this account, plus transfer records whose leg here has no ledger row),
//! - **other activity**: every other transaction in the account (spending, income, interest),
//! - **unexplained**: the rest. For investment accounts that is market growth (and income
//!   such as dividends, which stays summarized on statements). For cash accounts and debts it
//!   should be about zero; a large drop means a withdrawal or charge is missing.
//!
//! Work is done in *value* terms: an asset's value is its balance, a liability's value is
//! minus its balance (owing more is a lower value), so "worse than explained" is always a
//! negative unexplained amount. Results are reported back in balance terms.
//!
//! The same flows give investment returns: growth = end − start − net transfers, and a
//! Modified Dietz rate that weights each transfer by the time it was invested.

use chrono::NaiveDate;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::models::Account;
use crate::error::{AppError, AppResult};
use crate::services::investments::is_investment_account_type;
use crate::services::transfers::{self, Transfer};

/// Cash accounts and debts: an unexplained move this large (cents) is flagged.
const CASH_WARNING_CENTS: i64 = 2_500;
/// Investment accounts: a drop is flagged only when larger than both of these, since
/// markets move: it more likely means a withdrawal is missing.
const INVESTMENT_WARNING_CENTS: i64 = 50_000;
const INVESTMENT_WARNING_FRACTION: f64 = 0.15;

#[derive(Debug, Clone, Serialize)]
pub struct SnapshotPoint {
    pub date: String,
    pub balance_cents: i64,
    pub source: String,
}

/// One snapshot-to-snapshot period, in balance terms (a debt's balance is what is owed).
#[derive(Debug, Clone, Serialize)]
pub struct ReconciledPeriod {
    pub start_date: String,
    pub end_date: String,
    pub start_balance_cents: i64,
    pub end_balance_cents: i64,
    pub change_cents: i64,
    pub transfers_in_cents: i64,
    pub transfers_out_cents: i64,
    /// Non-transfer transactions: spending, income, interest.
    pub other_activity_cents: i64,
    /// `change - transfers - other activity`; market growth for investment accounts.
    pub unexplained_cents: i64,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BalanceWarning {
    pub account_id: String,
    pub account_name: String,
    pub start_date: String,
    pub end_date: String,
    pub unexplained_cents: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountDetail {
    pub account: Account,
    pub is_investment: bool,
    pub transaction_count: i64,
    pub snapshots: Vec<SnapshotPoint>,
    /// Newest first.
    pub periods: Vec<ReconciledPeriod>,
    pub transfers: Vec<Transfer>,
    /// Over the whole snapshot history, in balance terms.
    pub total_transfers_in_cents: i64,
    pub total_transfers_out_cents: i64,
    pub total_other_activity_cents: i64,
    pub total_unexplained_cents: i64,
    pub warnings: Vec<BalanceWarning>,
}

/// A movement of money into (+) or out of (−) the account, in value terms.
#[derive(Debug, Clone)]
struct Flow {
    date: NaiveDate,
    amount: i64,
    is_transfer: bool,
}

struct AccountData {
    account: Account,
    sign: i64,
    /// (date, value), ascending
    snapshots: Vec<(NaiveDate, i64, String)>,
    flows: Vec<Flow>,
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()
}

async fn load_account_data(pool: &SqlitePool, account: Account) -> AppResult<AccountData> {
    let sign = if account.account_class == "liability" { -1 } else { 1 };
    let snapshots: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT snapshot_date, balance_cents, source FROM balance_snapshots
         WHERE account_id = ?1 ORDER BY snapshot_date ASC",
    )
    .bind(&account.id)
    .fetch_all(pool)
    .await?;
    // A row counts on the day it posted, which is when the statement balance includes it.
    let txs: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT COALESCE(post_date, tx_date), amount_cents, is_transfer FROM transactions
         WHERE account_id = ?1",
    )
    .bind(&account.id)
    .fetch_all(pool)
    .await?;
    // Transfer records with no ledger row on this account's side.
    let external: Vec<(String, i64)> = sqlx::query_as(
        "SELECT transfer_date, CASE WHEN to_account_id = ?1 THEN amount_cents ELSE -amount_cents END
         FROM transfers
         WHERE (to_account_id = ?1 AND to_tx_id IS NULL)
            OR (from_account_id = ?1 AND from_tx_id IS NULL)",
    )
    .bind(&account.id)
    .fetch_all(pool)
    .await?;

    let mut flows: Vec<Flow> = txs
        .into_iter()
        .filter_map(|(d, amount, is_transfer)| {
            Some(Flow { date: parse_date(&d)?, amount, is_transfer: is_transfer != 0 })
        })
        .collect();
    flows.extend(external.into_iter().filter_map(|(d, amount)| {
        Some(Flow { date: parse_date(&d)?, amount, is_transfer: true })
    }));
    flows.sort_by_key(|f| f.date);

    Ok(AccountData {
        snapshots: snapshots
            .into_iter()
            .filter_map(|(d, b, src)| Some((parse_date(&d)?, sign * b, src)))
            .collect(),
        account,
        sign,
        flows,
    })
}

fn warning_for(is_investment: bool, start_value: i64, unexplained: i64, sign: i64) -> Option<String> {
    if is_investment {
        let threshold = INVESTMENT_WARNING_CENTS
            .max((start_value.abs() as f64 * INVESTMENT_WARNING_FRACTION) as i64);
        (unexplained < -threshold).then(|| {
            "Fell more than market moves usually explain. A withdrawal or transfer out may be missing."
                .to_string()
        })
    } else if unexplained <= -CASH_WARNING_CENTS {
        Some(if sign < 0 {
            "Owed more than the recorded charges explain. Some transactions may be missing.".to_string()
        } else {
            "Fell more than the recorded activity explains. A withdrawal or transfer out may be missing."
                .to_string()
        })
    } else if !is_investment && unexplained >= CASH_WARNING_CENTS * 4 && sign > 0 {
        // Large unexplained gains in a cash account usually mean a missing deposit, not a problem,
        // but they still leave the history incomplete.
        Some("Rose more than the recorded activity explains. A deposit or transfer in may be missing.".to_string())
    } else {
        None
    }
}

/// Cash accounts and cards: a row dated near a statement's closing date can be counted in
/// one period while the statement counts it in the next (e.g. a card without posting dates).
/// That shows up as unexplained amounts that cancel across neighbouring periods. A period's
/// warning is dropped when some run of up to [`TIMING_RUN`] consecutive periods including it
/// nets to less than [`CASH_WARNING_CENTS`].
const TIMING_RUN: usize = 4;

fn is_timing_difference(unexplained: &[i64], i: usize) -> bool {
    let n = unexplained.len();
    (i.saturating_sub(TIMING_RUN - 1)..=i).any(|a| {
        (i..n.min(a + TIMING_RUN)).any(|b| {
            b > a && unexplained[a..=b].iter().sum::<i64>().abs() < CASH_WARNING_CENTS
        })
    })
}

fn reconcile(data: &AccountData) -> Vec<ReconciledPeriod> {
    let is_investment = is_investment_account_type(&data.account.account_type);
    let mut periods = reconcile_raw(data);
    if !is_investment {
        let unexplained: Vec<i64> = periods.iter().map(|p| data.sign * p.unexplained_cents).collect();
        for (i, p) in periods.iter_mut().enumerate() {
            if p.warning.is_some() && is_timing_difference(&unexplained, i) {
                p.warning = None;
            }
        }
    }
    periods
}

fn reconcile_raw(data: &AccountData) -> Vec<ReconciledPeriod> {
    let is_investment = is_investment_account_type(&data.account.account_type);
    let s = data.sign;
    data.snapshots
        .windows(2)
        .map(|w| {
            let (d0, v0, _) = &w[0];
            let (d1, v1, _) = &w[1];
            let (mut t_in, mut t_out, mut other) = (0i64, 0i64, 0i64);
            for f in data.flows.iter().filter(|f| f.date > *d0 && f.date <= *d1) {
                if f.is_transfer {
                    if f.amount >= 0 {
                        t_in += f.amount;
                    } else {
                        t_out += -f.amount;
                    }
                } else {
                    other += f.amount;
                }
            }
            let change = v1 - v0;
            let unexplained = change - (t_in - t_out) - other;
            ReconciledPeriod {
                start_date: d0.to_string(),
                end_date: d1.to_string(),
                start_balance_cents: s * v0,
                end_balance_cents: s * v1,
                change_cents: s * change,
                // For a debt, money "in" pays it down: keep in/out from the account's view.
                transfers_in_cents: t_in,
                transfers_out_cents: t_out,
                other_activity_cents: s * other,
                unexplained_cents: s * unexplained,
                warning: warning_for(is_investment, *v0, unexplained, s),
            }
        })
        .collect()
}

fn warnings_from(account: &Account, periods: &[ReconciledPeriod]) -> Vec<BalanceWarning> {
    periods
        .iter()
        .filter_map(|p| {
            Some(BalanceWarning {
                account_id: account.id.clone(),
                account_name: account.name.clone(),
                start_date: p.start_date.clone(),
                end_date: p.end_date.clone(),
                unexplained_cents: p.unexplained_cents,
                message: p.warning.clone()?,
            })
        })
        .collect()
}

async fn fetch_account(pool: &SqlitePool, id: &str) -> AppResult<Account> {
    sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Account not found".to_string()))
}

pub async fn account_detail(pool: &SqlitePool, account_id: &str) -> AppResult<AccountDetail> {
    let account = fetch_account(pool, account_id).await?;
    let (transaction_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM transactions WHERE account_id = ?1")
            .bind(account_id)
            .fetch_one(pool)
            .await?;
    let data = load_account_data(pool, account).await?;
    let mut periods = reconcile(&data);
    let warnings = warnings_from(&data.account, &periods);
    let sum = |f: fn(&ReconciledPeriod) -> i64| periods.iter().map(f).sum::<i64>();
    let (t_in, t_out, other, unexplained) = (
        sum(|p| p.transfers_in_cents),
        sum(|p| p.transfers_out_cents),
        sum(|p| p.other_activity_cents),
        sum(|p| p.unexplained_cents),
    );
    periods.reverse();
    let transfers = transfers::list(pool, Some(account_id)).await?;
    Ok(AccountDetail {
        is_investment: is_investment_account_type(&data.account.account_type),
        transaction_count,
        snapshots: data
            .snapshots
            .iter()
            .map(|(d, v, src)| SnapshotPoint {
                date: d.to_string(),
                balance_cents: data.sign * v,
                source: src.clone(),
            })
            .collect(),
        account: data.account,
        periods,
        transfers,
        total_transfers_in_cents: t_in,
        total_transfers_out_cents: t_out,
        total_other_activity_cents: other,
        total_unexplained_cents: unexplained,
        warnings,
    })
}

/// Unexplained-drop warnings for every active account, newest first.
pub async fn all_warnings(pool: &SqlitePool) -> AppResult<Vec<BalanceWarning>> {
    let accounts =
        sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE is_archived = 0 ORDER BY name")
            .fetch_all(pool)
            .await?;
    let mut out = Vec::new();
    for account in accounts {
        let data = load_account_data(pool, account).await?;
        out.extend(warnings_from(&data.account, &reconcile(&data)));
    }
    out.sort_by(|a, b| b.end_date.cmp(&a.end_date).then(a.account_name.cmp(&b.account_name)));
    Ok(out)
}

// ── Investment returns ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct AccountReturn {
    pub account_id: String,
    pub account_name: String,
    pub account_type: String,
    /// `ledger`: transfers come from transactions and transfer records. `statements`: the
    /// account has none, so contributions reported on its statements are used (e.g. a 401(k)
    /// funded by payroll). `none`: neither, so all change counts as growth.
    pub flow_source: String,
    pub start_date: String,
    pub start_value_cents: i64,
    pub end_date: String,
    pub end_value_cents: i64,
    pub contributions_cents: i64,
    pub withdrawals_cents: i64,
    pub growth_cents: i64,
    pub return_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReturnsReport {
    pub range: String,
    pub from_date: Option<String>,
    pub accounts: Vec<AccountReturn>,
    pub total: Option<AccountReturn>,
}

/// Modified Dietz: growth over capital, each flow weighted by the share of the period it
/// was invested. `flows` are (days after start, amount).
fn dietz(start_value: i64, flows: &[(i64, i64)], total_days: i64, growth: i64) -> (f64, Option<f64>) {
    let t = total_days.max(1) as f64;
    let weighted: f64 = flows
        .iter()
        .map(|&(day, amt)| amt as f64 * ((t - day as f64) / t).clamp(0.0, 1.0))
        .sum();
    let capital = start_value as f64 + weighted;
    let pct = (capital > 100.0).then(|| growth as f64 / capital * 100.0);
    (capital, pct)
}

/// Statement-reported contributions for accounts with no ledger transfers, dated mid-period.
async fn statement_flows(
    pool: &SqlitePool,
    account_id: &str,
) -> AppResult<Vec<(NaiveDate, i64)>> {
    let rows: Vec<(String, Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT statement_date, period_start, employee_contributions_cents,
                employer_contributions_cents
         FROM investment_statements WHERE account_id = ?1",
    )
    .bind(account_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(end, start, ee, er)| {
            let end = parse_date(&end)?;
            let mid = start
                .as_deref()
                .and_then(parse_date)
                .map(|s| s + (end - s) / 2)
                .unwrap_or(end);
            (ee + er != 0).then_some((mid, ee + er))
        })
        .collect())
}

fn range_start(range: &str, today: NaiveDate) -> AppResult<Option<NaiveDate>> {
    use chrono::Datelike;
    Ok(match range {
        "ytd" => NaiveDate::from_ymd_opt(today.year(), 1, 1),
        "12m" => today.checked_sub_months(chrono::Months::new(12)),
        "all" => None,
        other => {
            return Err(AppError::BadRequest(format!(
                "Unknown range '{other}'; expected ytd, 12m or all"
            )))
        }
    })
}

/// Growth and return of each investment, retirement and HSA account over `range`
/// (`ytd`, `12m`, `all`), net of money moved in and out.
pub async fn investment_returns(pool: &SqlitePool, range: &str) -> AppResult<ReturnsReport> {
    let today = parse_date(&crate::date_util::today_str())
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("bad today date")))?;
    let from = range_start(range, today)?;
    let accounts = sqlx::query_as::<_, Account>(
        "SELECT * FROM accounts WHERE is_archived = 0
           AND account_type IN ('investment', 'retirement', 'hsa') ORDER BY name",
    )
    .fetch_all(pool)
    .await?;

    let mut out = Vec::new();
    let (mut tot_start, mut tot_end, mut tot_in, mut tot_out, mut tot_growth, mut tot_capital) =
        (0i64, 0i64, 0i64, 0i64, 0i64, 0f64);
    let (mut tot_from, mut tot_to): (Option<NaiveDate>, Option<NaiveDate>) = (None, None);

    for account in accounts {
        let data = load_account_data(pool, account).await?;
        let snaps = &data.snapshots;
        let Some(last) = snaps.last() else { continue };
        // Start at the last snapshot on or before the range start, else the first one.
        let start = from
            .and_then(|f| snaps.iter().rev().find(|s| s.0 <= f))
            .or_else(|| {
                snaps.iter().find(|s| from.is_none_or(|f| s.0 >= f))
            })
            .unwrap_or(&snaps[0]);
        let (d0, v0, d1, v1) = (start.0, start.1, last.0, last.1);

        let ledger: Vec<(NaiveDate, i64)> =
            data.flows.iter().filter(|f| f.is_transfer).map(|f| (f.date, f.amount)).collect();
        let (flow_source, all_flows) = if !ledger.is_empty() {
            ("ledger", ledger)
        } else {
            let st = statement_flows(pool, &data.account.id).await?;
            if st.is_empty() { ("none", st) } else { ("statements", st) }
        };
        let in_range: Vec<(i64, i64)> = all_flows
            .iter()
            .filter(|(d, _)| *d > d0 && *d <= d1)
            .map(|(d, a)| ((*d - d0).num_days(), *a))
            .collect();
        let contributions: i64 = in_range.iter().filter(|f| f.1 > 0).map(|f| f.1).sum();
        let withdrawals: i64 = in_range.iter().filter(|f| f.1 < 0).map(|f| -f.1).sum();
        let growth = v1 - v0 - (contributions - withdrawals);
        let days = (d1 - d0).num_days();
        let (capital, pct) = dietz(v0, &in_range, days, growth);

        tot_start += v0;
        tot_end += v1;
        tot_in += contributions;
        tot_out += withdrawals;
        tot_growth += growth;
        tot_capital += capital;
        tot_from = Some(tot_from.map_or(d0, |t| t.min(d0)));
        tot_to = Some(tot_to.map_or(d1, |t| t.max(d1)));

        out.push(AccountReturn {
            account_id: data.account.id.clone(),
            account_name: data.account.name.clone(),
            account_type: data.account.account_type.clone(),
            flow_source: flow_source.to_string(),
            start_date: d0.to_string(),
            start_value_cents: v0,
            end_date: d1.to_string(),
            end_value_cents: v1,
            contributions_cents: contributions,
            withdrawals_cents: withdrawals,
            growth_cents: growth,
            return_pct: pct,
        });
    }

    let total = (out.len() > 1).then(|| AccountReturn {
        account_id: String::new(),
        account_name: "All investment accounts".to_string(),
        account_type: String::new(),
        flow_source: String::new(),
        start_date: tot_from.map(|d| d.to_string()).unwrap_or_default(),
        start_value_cents: tot_start,
        end_date: tot_to.map(|d| d.to_string()).unwrap_or_default(),
        end_value_cents: tot_end,
        contributions_cents: tot_in,
        withdrawals_cents: tot_out,
        growth_cents: tot_growth,
        return_pct: (tot_capital > 100.0).then(|| tot_growth as f64 / tot_capital * 100.0),
    });

    Ok(ReturnsReport {
        range: range.to_string(),
        from_date: from.map(|d| d.to_string()),
        accounts: out,
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::{dietz, is_timing_difference};

    #[test]
    fn offsetting_neighbours_are_timing_differences() {
        // +$427.72 then -$419.06: one charge counted a period early.
        assert!(is_timing_difference(&[0, 42_772, -41_906, 0], 1));
        // A four-period chain that nets to zero.
        let chain = [-8_220, 14_959, -22_530, 15_791];
        assert!(is_timing_difference(&chain, 1));
        assert!(is_timing_difference(&chain, 3));
        // A drop nothing offsets is real.
        assert!(!is_timing_difference(&[0, -200_000, 0, 0], 1));
        assert!(!is_timing_difference(&[-200_000], 0));
    }

    #[test]
    fn dietz_weights_flows_by_time_invested() {
        // $1,000 start, $1,000 added halfway, ends at $2,100: $100 growth on $1,500 average.
        let (capital, pct) = dietz(100_000, &[(50, 100_000)], 100, 10_000);
        assert_eq!(capital, 150_000.0);
        assert!((pct.unwrap() - 6.6667).abs() < 0.001);
        // No capital, no rate.
        assert_eq!(dietz(0, &[], 30, 0).1, None);
    }
}
