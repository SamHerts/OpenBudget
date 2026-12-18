//! Recurring bill schedule + status engine.
//!
//! Key behaviors:
//! * Each cadence (weekly / biweekly / monthly / quarterly / semiannual / annual) produces real
//!   due dates. Multi-month bills (quarterly / semiannual / annual) are only "due" in the months
//!   their schedule anchor lands on; off-cycle months report `not_due` (with `cycle_paid` set when
//!   the active billing period has already been paid) and show the true next due date instead of a
//!   false "overdue".
//! * Monthly bills partition the calendar cleanly (disjoint, gapless windows) so in-month charges
//!   always match even if `due_day` is imprecise, while early/late boundary charges (±4 days for
//!   due days near the 1st or month-end) assign 1-to-1 to the right billing month.
//! * A bill is only `overdue` when its due date + grace has passed AND either the account's
//!   imported transactions cover that date or the account has no ledger history (manual tracking).
//!   When imported statements only cover up to an earlier date, the status is `awaiting`.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate};
use sqlx::SqlitePool;

use crate::date_util::last_day_of_month_date;
use crate::db::models::{BillPayment, RecurringBill};
use crate::error::{AppError, AppResult};
use crate::services::analytics::timeframes::parse_ym;
use crate::services::analytics::BillStatusItem;
use crate::services::bill_patterns::BillVendorMatcher;

/// Days after the due date before an unpaid bill is considered overdue (bank posting lag).
const OVERDUE_GRACE_DAYS: i64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    Weekly,
    Biweekly,
    Monthly,
    Quarterly,
    Semiannual,
    Annual,
}

impl Cadence {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "weekly" => Self::Weekly,
            "biweekly" => Self::Biweekly,
            "quarterly" => Self::Quarterly,
            "semiannual" | "semi-annual" | "semi_annual" | "biannual" => Self::Semiannual,
            "annual" | "yearly" => Self::Annual,
            _ => Self::Monthly,
        }
    }

    pub fn months(self) -> Option<i32> {
        match self {
            Self::Monthly => Some(1),
            Self::Quarterly => Some(3),
            Self::Semiannual => Some(6),
            Self::Annual => Some(12),
            Self::Weekly | Self::Biweekly => None,
        }
    }

    fn step_days(self) -> i64 {
        match self {
            Self::Weekly => 7,
            Self::Biweekly => 14,
            Self::Monthly => 30,
            Self::Quarterly => 91,
            Self::Semiannual => 182,
            Self::Annual => 365,
        }
    }

    /// (days before due, days after due) for non-monthly occurrences.
    fn match_window(self) -> (i64, i64) {
        match self {
            Self::Weekly => (2, 4),
            Self::Biweekly => (5, 8),
            Self::Monthly => (12, 17), // Monthly uses `monthly_period_window` instead
            Self::Quarterly => (30, 45),
            Self::Semiannual => (35, 50),
            Self::Annual => (45, 60),
        }
    }

    fn monthly_factor(self) -> f64 {
        match self {
            Self::Weekly => 52.0 / 12.0,
            Self::Biweekly => 26.0 / 12.0,
            Self::Monthly => 1.0,
            Self::Quarterly => 1.0 / 3.0,
            Self::Semiannual => 1.0 / 6.0,
            Self::Annual => 1.0 / 12.0,
        }
    }

    fn min_typical_day_samples(self) -> usize {
        match self {
            Self::Monthly => 3,
            Self::Quarterly | Self::Semiannual | Self::Annual => 2,
            Self::Weekly | Self::Biweekly => usize::MAX,
        }
    }
}

fn ym_index(y: i32, m: u32) -> i32 {
    y * 12 + m as i32 - 1
}

fn from_ym_index(i: i32) -> (i32, u32) {
    (i.div_euclid(12), (i.rem_euclid(12) + 1) as u32)
}

/// Due day clamped to the real month length (Feb 30 -> Feb 28/29, Apr 31 -> Apr 30).
fn clamp_day(y: i32, m: u32, day: i64) -> NaiveDate {
    let last = last_day_of_month_date(y, m).day();
    let d = (day.clamp(1, 31) as u32).min(last);
    NaiveDate::from_ymd_opt(y, m, d).expect("valid clamped date")
}

/// Disjoint, gapless payment matching window for a monthly bill in `(y, m)`.
///
/// - For due days near the start of the month (`<= 5`), shifts the window 4 days earlier so early
///   postings (e.g. Nov 30 for Dec 1) match the right month without overlapping prior months.
/// - For due days near month-end (`>= 26`), shifts the window 4 days later so weekend-delayed
///   postings (e.g. Dec 2 for Nov 30) match the right month.
/// - For mid-month due days (`6..=25`), covers the entire calendar month so an imprecise `due_day`
///   never causes a paid bill to miss its charge.
pub fn monthly_period_window(y: i32, m: u32, due_day: i64) -> (NaiveDate, NaiveDate) {
    let cur_idx = ym_index(y, m);
    if due_day <= 5 {
        let lo = clamp_day(y, m, due_day) - Duration::days(4);
        let (ny, nm) = from_ym_index(cur_idx + 1);
        let hi = clamp_day(ny, nm, due_day) - Duration::days(5);
        (lo, hi)
    } else if due_day >= 26 {
        let (py, pm) = from_ym_index(cur_idx - 1);
        let lo = clamp_day(py, pm, due_day) + Duration::days(5);
        let hi = clamp_day(y, m, due_day) + Duration::days(4);
        (lo, hi)
    } else {
        let lo = NaiveDate::from_ymd_opt(y, m, 1).expect("valid month start");
        let hi = last_day_of_month_date(y, m);
        (lo, hi)
    }
}

fn occurrence_match_window(cadence: Cadence, due: NaiveDate, due_day: i64) -> (NaiveDate, NaiveDate) {
    if cadence == Cadence::Monthly {
        monthly_period_window(due.year(), due.month(), due_day)
    } else {
        let (early, late) = cadence.match_window();
        (due - Duration::days(early), due + Duration::days(late))
    }
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok()
}

fn fmt(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn short(d: NaiveDate) -> String {
    d.format("%b %-d").to_string()
}

fn short_with_year(d: NaiveDate) -> String {
    d.format("%b %-d, %Y").to_string()
}

#[derive(Debug, Clone, Copy)]
pub struct BillSchedule {
    pub cadence: Cadence,
    pub due_day: i64,
    /// Known due date pinning the phase of non-monthly schedules.
    pub anchor: Option<NaiveDate>,
}

impl BillSchedule {
    pub fn occurrences_in_month(&self, y: i32, m: u32) -> Vec<NaiveDate> {
        match self.cadence.months() {
            Some(1) => vec![clamp_day(y, m, self.due_day)],
            Some(period) => {
                let Some(a) = self.anchor else {
                    // No anchor known: cannot place the bill; treat it as due this month.
                    return vec![clamp_day(y, m, self.due_day)];
                };
                let diff = ym_index(y, m) - ym_index(a.year(), a.month());
                if diff.rem_euclid(period) == 0 {
                    vec![clamp_day(y, m, self.due_day)]
                } else {
                    Vec::new()
                }
            }
            None => {
                let step = self.cadence.step_days();
                let first = NaiveDate::from_ymd_opt(y, m, 1).expect("valid month");
                let last = last_day_of_month_date(y, m);
                let anchor = self.anchor.unwrap_or_else(|| clamp_day(y, m, self.due_day));
                let delta = (first - anchor).num_days();
                let k0 = delta.div_euclid(step) + i64::from(delta.rem_euclid(step) != 0);
                let mut out = Vec::new();
                let mut d = anchor + Duration::days(k0 * step);
                while d <= last {
                    if d >= first {
                        out.push(d);
                    }
                    d += Duration::days(step);
                }
                out
            }
        }
    }

    /// First due date strictly after `after`.
    pub fn next_after(&self, after: NaiveDate) -> Option<NaiveDate> {
        let start = ym_index(after.year(), after.month());
        for i in start..start + 25 {
            let (y, m) = from_ym_index(i);
            if let Some(d) = self.occurrences_in_month(y, m).into_iter().find(|d| *d > after) {
                return Some(d);
            }
        }
        None
    }

    /// Most recent due date on or before `at`.
    pub fn prev_on_or_before(&self, at: NaiveDate) -> Option<NaiveDate> {
        let start = ym_index(at.year(), at.month());
        for i in (start - 24..=start).rev() {
            let (y, m) = from_ym_index(i);
            if let Some(d) = self
                .occurrences_in_month(y, m)
                .into_iter()
                .rev()
                .find(|d| *d <= at)
            {
                return Some(d);
            }
        }
        None
    }
}

/// Resolve the due date of a bill's occurrence in `month` using its configured schedule.
/// Returns `None` when the bill isn't due that month (e.g. a quarterly bill off-cycle).
pub fn occurrence_due_date_for_month(bill: &RecurringBill, month: &str) -> Option<String> {
    let (y, m) = parse_ym(month).ok()?;
    let sched = BillSchedule {
        cadence: Cadence::parse(&bill.frequency),
        due_day: bill.due_day,
        anchor: bill.anchor_date.as_deref().and_then(parse_date),
    };
    sched.occurrences_in_month(y, m).first().copied().map(fmt)
}

#[derive(Debug, Clone)]
struct MatchTx {
    id: String,
    date: NaiveDate,
    amount: i64,
}

fn circular_day_dist(a: i64, b: i64) -> i64 {
    let diff = (a - b).abs();
    diff.min(30 - diff).abs()
}

/// Most representative posting day-of-month across samples (handles 31 <-> 1 wraparound).
fn typical_day_of(dates: &[NaiveDate], min_samples: usize) -> Option<i64> {
    if dates.len() < min_samples {
        return None;
    }
    let doms: Vec<i64> = dates.iter().map(|d| d.day() as i64).collect();
    (1..=31i64).min_by_key(|&cand| doms.iter().map(|&d| circular_day_dist(d, cand)).sum::<i64>())
}

/// For month-based cadences, snap a boundary-crossing charge to its nominal due month only when
/// `due_day` sits near a month edge (e.g. Sep 30 charge for a bill due on the 1st -> Oct 1).
/// Mid-month due days stay in the charge's actual calendar month.
fn snap_to_due(date: NaiveDate, due_day: i64) -> NaiveDate {
    let idx = ym_index(date.year(), date.month());
    let same_month = clamp_day(date.year(), date.month(), due_day);
    if due_day <= 5 {
        let (ny, nm) = from_ym_index(idx + 1);
        let next_due = clamp_day(ny, nm, due_day);
        if (next_due - date).num_days().abs() <= 4 {
            return next_due;
        }
    } else if due_day >= 26 {
        let (py, pm) = from_ym_index(idx - 1);
        let prev_due = clamp_day(py, pm, due_day);
        if (date - prev_due).num_days().abs() <= 4 {
            return prev_due;
        }
    }
    same_month
}

#[derive(Debug, Clone)]
struct ExpenseLedgerRow {
    id: String,
    account_id: String,
    date: NaiveDate,
    amount: i64,
    merchant: String,
    raw_description: String,
}

async fn load_expense_ledger_rows(pool: &SqlitePool) -> AppResult<Vec<ExpenseLedgerRow>> {
    let rows: Vec<(String, String, String, i64, String, String)> = sqlx::query_as(
        r#"
        SELECT id, account_id, tx_date, ABS(amount_cents), merchant, raw_description
        FROM transactions
        WHERE amount_cents < 0
          AND is_transfer = 0
          AND is_excluded = 0
        ORDER BY tx_date ASC
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, account_id, d, amount, merchant, raw_description)| {
            Some(ExpenseLedgerRow {
                id,
                account_id,
                date: parse_date(&d)?,
                amount,
                merchant,
                raw_description,
            })
        })
        .collect())
}

fn filter_matching_txs(ledger: &[ExpenseLedgerRow], bill: &RecurringBill) -> Vec<MatchTx> {
    let Some(matcher) = BillVendorMatcher::from_bill(bill) else {
        return Vec::new();
    };
    ledger
        .iter()
        .filter(|row| {
            if let Some(ref acct) = bill.account_id
                && row.account_id != *acct
            {
                return false;
            }
            matcher.matches(&row.merchant, &row.raw_description)
        })
        .map(|row| MatchTx {
            id: row.id.clone(),
            date: row.date,
            amount: row.amount,
        })
        .collect()
}

/// Score a candidate transaction against an expected occurrence: prefer transactions whose amount
/// is within ±35% of the expected bill amount (so small ancillary fees at the same merchant don't
/// beat the real membership/bill charge), then closest date, then closest amount.
fn tx_match_key(tx: &MatchTx, due: NaiveDate, expected: i64) -> (u8, i64, i64) {
    let amt_diff = (tx.amount - expected).abs();
    let amt_tier = if expected > 0 && (amt_diff as f64 / expected as f64) <= 0.35 {
        0u8
    } else {
        1u8
    };
    let day_diff = (tx.date - due).num_days().abs();
    (amt_tier, day_diff, amt_diff)
}

struct OccurrenceResult {
    due: NaiveDate,
    expected: i64,
    paid: Option<(NaiveDate, i64)>,
    payment_id: Option<String>,
    manual_payment_id: Option<String>,
}

pub async fn compute_bills_for_month(
    pool: &SqlitePool,
    month: &str,
) -> AppResult<Vec<BillStatusItem>> {
    compute_bills_for_month_as_of(pool, month, crate::date_util::today()).await
}

pub async fn compute_bills_for_month_as_of(
    pool: &SqlitePool,
    month: &str,
    today: NaiveDate,
) -> AppResult<Vec<BillStatusItem>> {
    let (py, pm) = parse_ym(month)?;
    let period_start = NaiveDate::from_ymd_opt(py, pm, 1).expect("valid month");
    let period_end = last_day_of_month_date(py, pm);
    let today_s = fmt(today);

    let bills = sqlx::query_as::<_, RecurringBill>(
        "SELECT * FROM recurring_bills WHERE is_active = 1 ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;

    let cats: HashMap<String, String> =
        sqlx::query_as::<_, (String, String)>("SELECT id, name FROM categories")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();

    let accts: HashMap<String, String> =
        sqlx::query_as::<_, (String, String)>("SELECT id, name FROM accounts")
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();

    // Data freshness: latest non-future transaction per account (and overall).
    let freshness: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT account_id, MAX(tx_date) FROM transactions WHERE tx_date <= ?1 GROUP BY account_id",
    )
    .bind(&today_s)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let global_through: Option<NaiveDate> =
        freshness.values().filter_map(|d| parse_date(d)).max();

    let ledger_expenses = load_expense_ledger_rows(pool).await?;

    let mut claimed: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(bills.len());

    for bill in bills {
        let cadence = Cadence::parse(&bill.frequency);
        let txs = filter_matching_txs(&ledger_expenses, &bill);
        let historical_txs: Vec<&MatchTx> = {
            let up_to_today: Vec<&MatchTx> = txs.iter().filter(|t| t.date <= today).collect();
            if up_to_today.is_empty() {
                txs.iter().collect()
            } else {
                up_to_today
            }
        };

        let payments: Vec<BillPayment> = sqlx::query_as(
            "SELECT * FROM bill_payments WHERE bill_id = ?1 ORDER BY billing_month ASC",
        )
        .bind(&bill.id)
        .fetch_all(pool)
        .await?;
        let payments_by_month: HashMap<&str, &BillPayment> =
            payments.iter().map(|p| (p.billing_month.as_str(), p)).collect();

        // ── Resolve schedule anchor (configured, else inferred from real transaction/statement evidence) ──
        let configured_anchor = bill.anchor_date.as_deref().and_then(parse_date);
        let effective_anchor = if cadence == Cadence::Monthly {
            None
        } else if configured_anchor.is_some() {
            configured_anchor
        } else {
            // Prefer real matched transactions and statement-backed bill_payments over manual clicks
            // so a user manually clicking "Mark Paid" on an off-cycle month can never hijack the cycle.
            let latest_tx_anchor = historical_txs.last().map(|t| match cadence.months() {
                Some(_) => snap_to_due(t.date, bill.due_day),
                None => t.date,
            });
            let latest_doc_payment = payments
                .iter()
                .filter(|p| p.document_id.is_some())
                .filter_map(|p| parse_date(&p.due_date))
                .max();
            let real_evidence = match (latest_tx_anchor, latest_doc_payment) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            real_evidence.or_else(|| {
                payments
                    .iter()
                    .filter(|p| p.status == "paid")
                    .filter_map(|p| parse_date(&p.due_date))
                    .max()
            })
        };

        let sched = BillSchedule {
            cadence,
            due_day: bill.due_day,
            anchor: effective_anchor,
        };

        // ── Occurrences in the viewed month ──
        // Statement-backed bill_payments can refine or establish the month's due date; manual rows
        // refine the date only when the bill is already due this month (or has no anchor at all).
        let mut dues = sched.occurrences_in_month(py, pm);
        if let Some(row) = payments_by_month.get(month)
            && let Some(row_due) = parse_date(&row.due_date)
            && row_due.year() == py
            && row_due.month() == pm
            && (row.document_id.is_some() || !dues.is_empty() || effective_anchor.is_none())
            && dues.len() <= 1
        {
            dues = vec![row_due];
        }
        let is_due_in_period = !dues.is_empty();

        // ── Match each occurrence to a manual payment or a posted transaction ──
        let mut occs: Vec<OccurrenceResult> = Vec::new();
        for due in &dues {
            let occ_month = format!("{:04}-{:02}", due.year(), due.month());
            let row = if dues.len() == 1 {
                payments_by_month.get(occ_month.as_str()).copied()
            } else {
                None
            };
            let expected = row
                .filter(|r| r.amount_cents > 0)
                .map(|r| r.amount_cents)
                .unwrap_or(bill.expected_amount_cents);

            let (lo, hi) = occurrence_match_window(cadence, *due, bill.due_day);
            let best_tx = txs
                .iter()
                .filter(|t| t.date >= lo && t.date <= hi && !claimed.contains(&t.id))
                .min_by_key(|t| tx_match_key(t, *due, expected));

            if let Some(t) = best_tx {
                claimed.insert(t.id.clone());
                let manual_id = row
                    .filter(|r| r.status == "paid" && r.document_id.is_none())
                    .map(|r| r.id.clone());
                occs.push(OccurrenceResult {
                    due: *due,
                    expected,
                    paid: Some((t.date, t.amount)),
                    payment_id: row.map(|r| r.id.clone()),
                    manual_payment_id: manual_id,
                });
                continue;
            }

            if let Some(r) = row.filter(|r| r.status == "paid") {
                let pd = r.paid_date.as_deref().and_then(parse_date).unwrap_or(*due);
                occs.push(OccurrenceResult {
                    due: *due,
                    expected,
                    paid: Some((pd, r.amount_cents)),
                    payment_id: Some(r.id.clone()),
                    manual_payment_id: r.document_id.is_none().then(|| r.id.clone()),
                });
                continue;
            }

            occs.push(OccurrenceResult {
                due: *due,
                expected,
                paid: None,
                payment_id: row.map(|r| r.id.clone()),
                manual_payment_id: None,
            });
        }

        // ── History stats (strictly before the viewed month) ──
        let hist: Vec<&MatchTx> = historical_txs
            .iter()
            .copied()
            .filter(|t| t.date < period_start)
            .collect();
        let mut hist_amounts: Vec<i64> = hist.iter().rev().take(6).map(|t| t.amount).collect();
        if hist_amounts.is_empty() {
            hist_amounts = payments
                .iter()
                .rev()
                .filter(|p| p.status == "paid" && p.billing_month.as_str() < month)
                .take(6)
                .map(|p| p.amount_cents)
                .collect();
        }
        let avg_6m = (!hist_amounts.is_empty())
            .then(|| hist_amounts.iter().sum::<i64>() / hist_amounts.len() as i64);

        let recent_dates: Vec<NaiveDate> =
            historical_txs.iter().rev().take(6).map(|t| t.date).collect();
        let typical_day = cadence
            .months()
            .and_then(|_| typical_day_of(&recent_dates, cadence.min_typical_day_samples()));
        let due_day_mismatch =
            typical_day.is_some_and(|td| circular_day_dist(td, bill.due_day) > 3);

        let last_paid_date = {
            let tx_last = historical_txs.iter().map(|t| t.date).max();
            let doc_or_manual_last = payments
                .iter()
                .filter(|p| p.status == "paid" && (p.document_id.is_some() || tx_last.is_none()))
                .filter_map(|p| p.paid_date.as_deref().and_then(parse_date))
                .max();
            tx_last.max(doc_or_manual_last).map(fmt)
        };

        let data_through: Option<NaiveDate> = match bill.account_id.as_deref() {
            Some(aid) => freshness.get(aid).and_then(|d| parse_date(d)),
            None => global_through,
        };

        // ── Check whether an off-cycle bill's active cycle was already paid ──
        let off_cycle_paid_date: Option<NaiveDate> = if !is_due_in_period {
            sched.prev_on_or_before(period_end).and_then(|prev_due| {
                let (lo, hi) = occurrence_match_window(cadence, prev_due, bill.due_day);
                if let Some(t) = txs
                    .iter()
                    .filter(|t| t.date >= lo && t.date <= hi)
                    .min_by_key(|t| tx_match_key(t, prev_due, bill.expected_amount_cents))
                {
                    return Some(t.date);
                }
                let prev_ym = format!("{:04}-{:02}", prev_due.year(), prev_due.month());
                payments_by_month
                    .get(prev_ym.as_str())
                    .filter(|p| p.status == "paid")
                    .map(|p| p.paid_date.as_deref().and_then(parse_date).unwrap_or(prev_due))
            })
        } else {
            None
        };

        // ── Aggregate status ──
        let occurrences = occs.len() as i64;
        let paid_occurrences = occs.iter().filter(|o| o.paid.is_some()).count() as i64;
        let first_unpaid = occs.iter().find(|o| o.paid.is_none());
        let last_occ_due = occs.last().map(|o| o.due);
        let next_due_date = match last_occ_due {
            Some(d) => sched.next_after(d),
            None => sched.next_after(period_start - Duration::days(1)),
        };

        let (status, status_detail, focus_due, cycle_paid): (String, String, NaiveDate, bool) =
            if !is_due_in_period {
                let nd = next_due_date.unwrap_or(period_start);
                if let Some(cpd) = off_cycle_paid_date {
                    (
                        "not_due".into(),
                        format!("Paid {} · next due {}", short(cpd), short_with_year(nd)),
                        nd,
                        true,
                    )
                } else {
                    (
                        "not_due".into(),
                        format!("Not due this month · next due {}", short_with_year(nd)),
                        nd,
                        false,
                    )
                }
            } else if let Some(o) = first_unpaid {
                let days_past = (today - o.due).num_days();
                if days_past <= 0 {
                    let label = match -days_past {
                        0 => "Due today".to_string(),
                        1 => "Due tomorrow".to_string(),
                        n => format!("Due in {n} days"),
                    };
                    ("upcoming".into(), label, o.due, false)
                } else if days_past <= OVERDUE_GRACE_DAYS {
                    (
                        "upcoming".into(),
                        format!("Due {} · payment may still be posting", short(o.due)),
                        o.due,
                        false,
                    )
                } else {
                    match data_through {
                        Some(dt) if dt < o.due + Duration::days(OVERDUE_GRACE_DAYS) => (
                            "awaiting".into(),
                            format!(
                                "Due {} · statements imported through {}",
                                short(o.due),
                                short(dt)
                            ),
                            o.due,
                            false,
                        ),
                        Some(_) => (
                            "overdue".into(),
                            format!("No payment found · {days_past} days past due"),
                            o.due,
                            false,
                        ),
                        None => (
                            "overdue".into(),
                            format!("No payment recorded · {days_past} days past due"),
                            o.due,
                            false,
                        ),
                    }
                }
            } else {
                let last = occs.last().expect("paid implies occurrences");
                let (pd, _) = last.paid.expect("all paid");
                let delta = (pd - last.due).num_days();
                let timing = match delta {
                    0 => "on due date".to_string(),
                    -1 => "1 day early".to_string(),
                    d if d < 0 => format!("{} days early", -d),
                    1 => "1 day after due".to_string(),
                    d => format!("{d} days after due"),
                };
                let detail = if occurrences > 1 {
                    format!("All {occurrences} payments found · last {}", short(pd))
                } else {
                    format!("Paid {} · {timing}", short(pd))
                };
                ("paid".into(), detail, last.due, true)
            };

        // ── Amounts ──
        let paid_amount: i64 = occs.iter().filter_map(|o| o.paid.map(|p| p.1)).sum();
        let actual_amount: i64 = if is_due_in_period {
            occs.iter()
                .map(|o| o.paid.map(|p| p.1).unwrap_or(o.expected))
                .sum()
        } else {
            bill.expected_amount_cents
        };
        let paid_date = occs.iter().filter_map(|o| o.paid.map(|p| p.0)).max().map(fmt);

        // Credit-card reimbursement offset: match a credit posted near the payment.
        let per_occ_offset = bill.offset_cents.max(0);
        let mut offset_amount = (per_occ_offset * occurrences.max(1)).min(actual_amount);
        let mut offset_matched = false;
        if is_due_in_period && !bill.offset_pattern.trim().is_empty() {
            let ref_date = occs
                .iter()
                .filter_map(|o| o.paid.map(|p| p.0))
                .max()
                .unwrap_or(focus_due);
            // Same literal, case-insensitive `contains` matcher (and the same
            // exclusion rules) as the main bill match, rather than SQL LIKE.
            let offset_matcher = BillVendorMatcher::new("contains", &bill.offset_pattern)
                .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;
            let credit_rows: Vec<(i64, String, String)> = sqlx::query_as(
                r#"
                SELECT amount_cents, merchant, raw_description
                FROM transactions
                WHERE tx_date BETWEEN ?1 AND ?2
                  AND amount_cents > 0
                  AND is_transfer = 0
                  AND is_excluded = 0
                  AND (?3 IS NULL OR account_id = ?3)
                "#,
            )
            .bind(fmt(ref_date - Duration::days(3)))
            .bind(fmt(ref_date + Duration::days(20)))
            .bind(&bill.account_id)
            .fetch_all(pool)
            .await?;
            if let Some(camt) = credit_rows
                .into_iter()
                .filter(|(_, merchant, raw)| offset_matcher.matches(merchant, raw))
                .map(|(camt, _, _)| camt)
                .min_by_key(|camt| (camt - actual_amount).abs())
            {
                offset_amount = camt.min(actual_amount).max(0);
                offset_matched = true;
            }
        }
        let net_amount = (actual_amount - offset_amount).max(0);

        let monthly_equivalent = ((bill.expected_amount_cents - per_occ_offset).max(0) as f64
            * cadence.monthly_factor())
        .round() as i64;

        // Drift only makes sense once a real charge has posted.
        let baseline = avg_6m.unwrap_or(bill.expected_amount_cents);
        let last_paid_amt = occs.iter().rev().find_map(|o| o.paid.map(|p| p.1));
        let drift_pct = match (last_paid_amt, baseline > 0) {
            (Some(amt), true) => Some(((amt - baseline) as f64 / baseline as f64) * 100.0),
            _ => None,
        };
        let is_anomaly = drift_pct.is_some_and(|d| d >= 15.0);

        let payment_id = occs.iter().find_map(|o| o.payment_id.clone());
        let manual_payment_id = occs.iter().find_map(|o| o.manual_payment_id.clone());
        let category_name = bill.category_id.as_ref().and_then(|cid| cats.get(cid)).cloned();
        let account_name = bill.account_id.as_ref().and_then(|aid| accts.get(aid)).cloned();

        items.push(BillStatusItem {
            category_name,
            account_name,
            due_date: fmt(focus_due),
            status,
            status_detail,
            is_due_in_period,
            cycle_paid,
            occurrences_in_period: occurrences,
            paid_occurrences,
            due_dates: occs.iter().map(|o| fmt(o.due)).collect(),
            next_due_date: next_due_date.map(fmt),
            days_until_due: (focus_due - today).num_days(),
            actual_amount_cents: actual_amount,
            paid_amount_cents: paid_amount,
            offset_amount_cents: offset_amount,
            offset_matched,
            net_amount_cents: net_amount,
            monthly_equivalent_cents: monthly_equivalent,
            paid_date,
            last_paid_date,
            avg_6m_cents: avg_6m,
            drift_pct,
            is_anomaly,
            payment_id,
            manual_payment_id,
            data_through: data_through.map(fmt),
            typical_day,
            due_day_mismatch,
            effective_anchor_date: effective_anchor.map(fmt),
            bill,
        });
    }

    items.sort_by(|a, b| {
        b.is_due_in_period
            .cmp(&a.is_due_in_period)
            .then_with(|| a.due_date.cmp(&b.due_date))
            .then_with(|| a.bill.name.cmp(&b.bill.name))
    });

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        parse_date(s).unwrap()
    }

    #[test]
    fn monthly_clamps_to_real_month_end() {
        let s = BillSchedule {
            cadence: Cadence::Monthly,
            due_day: 31,
            anchor: None,
        };
        assert_eq!(s.occurrences_in_month(2026, 2), vec![d("2026-02-28")]);
        assert_eq!(s.occurrences_in_month(2026, 4), vec![d("2026-04-30")]);
        assert_eq!(s.occurrences_in_month(2026, 12), vec![d("2026-12-31")]);
    }

    #[test]
    fn monthly_windows_partition_calendar_without_gaps_or_overlap() {
        for due_day in [1, 3, 5, 15, 25, 26, 30, 31] {
            let (_, hi_nov) = monthly_period_window(2026, 11, due_day);
            let (lo_dec, hi_dec) = monthly_period_window(2026, 12, due_day);
            let (lo_jan, _) = monthly_period_window(2027, 1, due_day);
            assert_eq!(hi_nov + Duration::days(1), lo_dec, "due_day={due_day} nov->dec");
            assert_eq!(hi_dec + Duration::days(1), lo_jan, "due_day={due_day} dec->jan");
        }
        // Early charge Nov 30 belongs to Dec 1, NOT Nov 1
        let (lo_nov, hi_nov) = monthly_period_window(2026, 11, 1);
        let (lo_dec, hi_dec) = monthly_period_window(2026, 12, 1);
        assert!(d("2026-10-31") >= lo_nov && d("2026-10-31") <= hi_nov);
        assert!(d("2026-11-30") >= lo_dec && d("2026-11-30") <= hi_dec);
        // Mid-month bill with imprecise due_day=15 still matches day 1 charge in same month
        let (lo_sep, hi_sep) = monthly_period_window(2026, 9, 15);
        assert!(d("2026-09-01") >= lo_sep && d("2026-09-01") <= hi_sep);
    }

    #[test]
    fn quarterly_and_semiannual_only_due_on_cycle_months() {
        let q = BillSchedule {
            cadence: Cadence::Quarterly,
            due_day: 15,
            anchor: Some(d("2026-09-15")),
        };
        assert_eq!(q.occurrences_in_month(2026, 12), vec![d("2026-12-15")]);
        assert!(q.occurrences_in_month(2026, 11).is_empty());
        assert!(q.occurrences_in_month(2027, 1).is_empty());
        assert_eq!(q.occurrences_in_month(2026, 6), vec![d("2026-06-15")]);
        assert_eq!(q.next_after(d("2026-12-15")), Some(d("2027-03-15")));
        assert_eq!(q.prev_on_or_before(d("2026-11-30")), Some(d("2026-09-15")));

        let sa = BillSchedule {
            cadence: Cadence::Semiannual,
            due_day: 10,
            anchor: Some(d("2026-04-10")),
        };
        assert_eq!(sa.occurrences_in_month(2026, 4), vec![d("2026-04-10")]);
        assert_eq!(sa.occurrences_in_month(2026, 10), vec![d("2026-10-10")]);
        assert!(sa.occurrences_in_month(2026, 7).is_empty());
        assert_eq!(sa.next_after(d("2026-10-10")), Some(d("2027-04-10")));
    }

    #[test]
    fn annual_next_due_rolls_a_year() {
        let s = BillSchedule {
            cadence: Cadence::Annual,
            due_day: 6,
            anchor: Some(d("2025-10-06")),
        };
        assert_eq!(s.occurrences_in_month(2026, 10), vec![d("2026-10-06")]);
        assert!(s.occurrences_in_month(2026, 12).is_empty());
        assert_eq!(s.next_after(d("2026-11-30")), Some(d("2027-10-06")));
        assert_eq!(s.prev_on_or_before(d("2026-12-31")), Some(d("2026-10-06")));
    }

    #[test]
    fn biweekly_and_weekly_produce_every_occurrence_in_month() {
        let s = BillSchedule {
            cadence: Cadence::Biweekly,
            due_day: 1,
            anchor: Some(d("2026-11-27")),
        };
        assert_eq!(
            s.occurrences_in_month(2026, 12),
            vec![d("2026-12-11"), d("2026-12-25")]
        );
        let w = BillSchedule {
            cadence: Cadence::Weekly,
            due_day: 1,
            anchor: Some(d("2026-12-02")),
        };
        assert_eq!(w.occurrences_in_month(2026, 12).len(), 5);
    }

    #[test]
    fn snap_assigns_boundary_charges_cleanly() {
        assert_eq!(snap_to_due(d("2026-09-30"), 1), d("2026-10-01"));
        assert_eq!(snap_to_due(d("2026-10-02"), 30), d("2026-09-30"));
        assert_eq!(snap_to_due(d("2026-09-30"), 15), d("2026-09-15"));
        assert_eq!(snap_to_due(d("2026-08-04"), 4), d("2026-08-04"));
    }

    #[test]
    fn typical_day_handles_month_wrap() {
        let dates = [
            d("2026-08-31"),
            d("2026-09-01"),
            d("2026-10-02"),
            d("2026-11-01"),
        ];
        let td = typical_day_of(&dates, 3).unwrap();
        assert!(circular_day_dist(td, 1) <= 1, "got {td}");
    }

    #[test]
    fn tx_match_prefers_expected_amount_over_small_ancillary_charge() {
        let real = MatchTx {
            id: "1".into(),
            date: d("2026-09-15"),
            amount: 8755,
        };
        let fee = MatchTx {
            id: "2".into(),
            date: d("2026-09-25"),
            amount: 1200,
        };
        // Even if due_day was misconfigured to 24 (closer to fee), real membership amount wins
        assert!(tx_match_key(&real, d("2026-09-24"), 8755) < tx_match_key(&fee, d("2026-09-24"), 8755));
    }
}
