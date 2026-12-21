//! Splits mortgage payments in the ledger into principal, interest and escrow.
//!
//! A mortgage payment is one outflow in checking, but only its interest and escrow are
//! spending: the principal part pays down the loan and counts as Saved/Invested. Each
//! payment is matched to the mortgage statement that billed it:
//!
//! - **due**: the statement's amount due equals the payment exactly, and the payment was
//!   made between [`EARLY_DAYS`] before and [`LATE_DAYS`] after the statement's due date.
//!   The split is the statement's principal / interest / escrow due.
//! - **ytd** (fallback): the statement's year-to-date totals add up to exactly this one
//!   payment and the payment was made up to [`YTD_WINDOW_DAYS`] before the statement.
//!   This covers the first payment of a year when the statement that billed it (from
//!   December) was never imported.
//!
//! As with transfer matching, a pair is linked only when each side is the other's unique
//! closest candidate, so equal payments never cross-link by guesswork. Payments with no
//! matching statement stay whole in spending.
//!
//! The `mortgage_payment_splits` table is derived data: [`rebuild_in`] recomputes all of
//! it, and runs at startup and after imports (next to transfer matching).

use std::collections::HashSet;

use chrono::NaiveDate;
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::services::transfers::unique_closest;

/// A payment can be made this many days before the due date.
pub const EARLY_DAYS: i64 = 20;
/// A payment can be made this many days after the due date (covers the usual 15-day grace period).
pub const LATE_DAYS: i64 = 16;
/// For the year-to-date fallback, how many days before the statement the payment can be.
pub const YTD_WINDOW_DAYS: i64 = 20;

#[derive(Debug, Clone)]
pub struct StatementAmounts {
    pub id: String,
    pub statement_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub payment_due_cents: i64,
    pub principal_due_cents: i64,
    pub interest_due_cents: i64,
    pub escrow_due_cents: i64,
    pub ytd_principal_cents: i64,
    pub ytd_interest_cents: i64,
    pub ytd_escrow_cents: i64,
}

impl StatementAmounts {
    /// `(principal, interest, escrow)` of the payment this statement bills. The escrow
    /// part absorbs any remainder (e.g. when the parser found no escrow line), so the
    /// three always add up to the amount due.
    fn due_split(&self) -> Option<(i64, i64, i64)> {
        let (p, i) = (self.principal_due_cents, self.interest_due_cents);
        if self.payment_due_cents <= 0 || p < 0 || i < 0 || p + i == 0 {
            return None;
        }
        let e = self.payment_due_cents - p - i;
        (e >= 0).then_some((p, i, e))
    }

    fn ytd_split(&self) -> Option<(i64, i64, i64)> {
        let (p, i, e) = (self.ytd_principal_cents, self.ytd_interest_cents, self.ytd_escrow_cents);
        (p >= 0 && i >= 0 && e >= 0 && p + i > 0).then_some((p, i, e))
    }
}

#[derive(Debug, Clone)]
pub struct Payment {
    pub transaction_id: String,
    pub date: NaiveDate,
    /// Positive amount that left the account.
    pub amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentSplit {
    pub transaction_id: String,
    pub statement_id: String,
    pub principal_cents: i64,
    pub interest_cents: i64,
    pub escrow_cents: i64,
    pub basis: &'static str,
}

/// Links mutually unique closest `(statement, payment)` pairs from `candidates`
/// (`(statement index, payment index, distance in days)`).
fn mutual_pairs(candidates: &[(usize, usize, i64)]) -> Vec<(usize, usize)> {
    let best_for_stmt = unique_closest(candidates.iter().copied());
    let best_for_pay = unique_closest(candidates.iter().map(|&(s, p, d)| (p, s, d)));
    let mut out: Vec<(usize, usize)> = best_for_stmt
        .into_iter()
        .filter_map(|(s, p)| p.map(|p| (s, p)))
        .filter(|&(s, p)| best_for_pay.get(&p) == Some(&Some(s)))
        .collect();
    out.sort_unstable();
    out
}

/// Matches payments to the statements that billed them. Pure; see the module docs.
pub fn match_payments(statements: &[StatementAmounts], payments: &[Payment]) -> Vec<PaymentSplit> {
    let mut splits = Vec::new();
    let mut used_payments: HashSet<usize> = HashSet::new();

    // 1. By due date and amount due.
    let mut due_candidates = Vec::new();
    for (si, s) in statements.iter().enumerate() {
        let (Some(due), Some((_, _, _))) = (s.due_date, s.due_split()) else {
            continue;
        };
        for (pi, p) in payments.iter().enumerate() {
            let days_after_due = (p.date - due).num_days();
            if p.amount_cents == s.payment_due_cents
                && (-EARLY_DAYS..=LATE_DAYS).contains(&days_after_due)
            {
                due_candidates.push((si, pi, days_after_due.abs()));
            }
        }
    }
    for (si, pi) in mutual_pairs(&due_candidates) {
        let s = &statements[si];
        let (principal, interest, escrow) = s.due_split().expect("filtered above");
        used_payments.insert(pi);
        splits.push(PaymentSplit {
            transaction_id: payments[pi].transaction_id.clone(),
            statement_id: s.id.clone(),
            principal_cents: principal,
            interest_cents: interest,
            escrow_cents: escrow,
            basis: "due",
        });
    }

    // 2. Year-to-date totals that describe exactly one payment.
    let mut ytd_candidates = Vec::new();
    for (si, s) in statements.iter().enumerate() {
        let Some((p, i, e)) = s.ytd_split() else {
            continue;
        };
        for (pi, pay) in payments.iter().enumerate() {
            if used_payments.contains(&pi) {
                continue;
            }
            let days_before = (s.statement_date - pay.date).num_days();
            if pay.amount_cents == p + i + e && (0..=YTD_WINDOW_DAYS).contains(&days_before) {
                ytd_candidates.push((si, pi, days_before));
            }
        }
    }
    for (si, pi) in mutual_pairs(&ytd_candidates) {
        let s = &statements[si];
        let (principal, interest, escrow) = s.ytd_split().expect("filtered above");
        splits.push(PaymentSplit {
            transaction_id: payments[pi].transaction_id.clone(),
            statement_id: s.id.clone(),
            principal_cents: principal,
            interest_cents: interest,
            escrow_cents: escrow,
            basis: "ytd",
        });
    }

    splits
}

type StatementRow = (String, String, Option<String>, i64, i64, i64, i64, i64, i64, i64);

/// Recomputes every mortgage payment split inside the caller's transaction.
/// Returns the number of payments split.
pub async fn rebuild_in(db: &mut sqlx::SqliteConnection) -> AppResult<usize> {
    let rows: Vec<StatementRow> = sqlx::query_as(
        r#"
        SELECT id, statement_date, due_date, payment_due_cents, principal_due_cents,
               interest_due_cents, escrow_due_cents, ytd_principal_cents,
               ytd_interest_cents, ytd_escrow_cents
        FROM mortgage_statements
        "#,
    )
    .fetch_all(&mut *db)
    .await?;
    let parse = |s: &str| NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok();
    let statements: Vec<StatementAmounts> = rows
        .into_iter()
        .filter_map(|(id, sd, dd, pay, p, i, e, yp, yi, ye)| {
            Some(StatementAmounts {
                id,
                statement_date: parse(&sd)?,
                due_date: dd.as_deref().and_then(parse),
                payment_due_cents: pay,
                principal_due_cents: p,
                interest_due_cents: i,
                escrow_due_cents: e,
                ytd_principal_cents: yp,
                ytd_interest_cents: yi,
                ytd_escrow_cents: ye,
            })
        })
        .collect();

    // Only outflows whose amount equals some statement's amount due or year-to-date total.
    // Loan accounts' own rows (e.g. a servicer's ledger) are never the payment.
    let payment_rows: Vec<(String, String, i64)> = sqlx::query_as(
        r#"
        SELECT t.id, t.tx_date, -t.amount_cents
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        WHERE t.amount_cents < 0
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND a.account_type NOT IN ('mortgage', 'loan')
          AND -t.amount_cents IN (
              SELECT payment_due_cents FROM mortgage_statements
              UNION
              SELECT ytd_principal_cents + ytd_interest_cents + ytd_escrow_cents
              FROM mortgage_statements
          )
        "#,
    )
    .fetch_all(&mut *db)
    .await?;
    let payments: Vec<Payment> = payment_rows
        .into_iter()
        .filter_map(|(id, d, amt)| {
            Some(Payment { transaction_id: id, date: parse(&d)?, amount_cents: amt })
        })
        .collect();

    let splits = match_payments(&statements, &payments);

    sqlx::query("DELETE FROM mortgage_payment_splits").execute(&mut *db).await?;
    for s in &splits {
        sqlx::query(
            r#"
            INSERT INTO mortgage_payment_splits (
                transaction_id, mortgage_statement_id, principal_cents, interest_cents,
                escrow_cents, match_basis
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
        )
        .bind(&s.transaction_id)
        .bind(&s.statement_id)
        .bind(s.principal_cents)
        .bind(s.interest_cents)
        .bind(s.escrow_cents)
        .bind(s.basis)
        .execute(&mut *db)
        .await?;
    }
    Ok(splits.len())
}

/// [`rebuild_in`] in its own transaction.
pub async fn rebuild(pool: &SqlitePool) -> AppResult<usize> {
    let mut tx = pool.begin().await?;
    let n = rebuild_in(&mut tx).await?;
    tx.commit().await?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn stmt(id: &str, date: &str, due: &str, ytd: (i64, i64, i64)) -> StatementAmounts {
        StatementAmounts {
            id: id.into(),
            statement_date: d(date),
            due_date: Some(d(due)),
            payment_due_cents: 218_342,
            principal_due_cents: 40_218,
            interest_due_cents: 151_266,
            escrow_due_cents: 26_858,
            ytd_principal_cents: ytd.0,
            ytd_interest_cents: ytd.1,
            ytd_escrow_cents: ytd.2,
        }
    }

    fn pay(id: &str, date: &str, amt: i64) -> Payment {
        Payment { transaction_id: id.into(), date: d(date), amount_cents: amt }
    }

    #[test]
    fn payments_match_the_statement_that_billed_them() {
        let statements = vec![
            // First statement of the year: its YTD covers the January payment only.
            stmt("jan", "2026-01-06", "2026-02-01", (40_009, 151_475, 26_858)),
            // Its YTD covers two payments, so it can only match by due date.
            stmt("feb", "2026-02-04", "2026-03-01", (80_227, 302_741, 53_716)),
        ];
        let payments = vec![
            pay("p-jan", "2026-01-05", 218_342),
            pay("p-feb", "2026-02-04", 218_342),
            pay("p-mar", "2026-03-04", 218_342),
            pay("other", "2026-02-05", 12_345),
        ];
        let mut splits = match_payments(&statements, &payments);
        splits.sort_by(|a, b| a.transaction_id.cmp(&b.transaction_id));
        let got: Vec<(&str, &str, i64, &str)> = splits
            .iter()
            .map(|s| (s.transaction_id.as_str(), s.statement_id.as_str(), s.principal_cents, s.basis))
            .collect();
        assert_eq!(
            got,
            vec![
                ("p-feb", "jan", 40_218, "due"),
                ("p-jan", "jan", 40_009, "ytd"),
                ("p-mar", "feb", 40_218, "due"),
            ]
        );
        for s in &splits {
            assert_eq!(s.principal_cents + s.interest_cents + s.escrow_cents, 218_342);
        }
    }

    #[test]
    fn ambiguous_or_out_of_window_payments_stay_unsplit() {
        let statements = vec![stmt("s", "2026-01-06", "2026-02-01", (0, 0, 0))];
        // Two equal payments the same distance from the due date: a tie, so neither.
        let tied = vec![pay("a", "2026-01-29", 218_342), pay("b", "2026-02-04", 218_342)];
        assert!(match_payments(&statements, &tied).is_empty());
        // Too late (past the grace window) or the wrong amount.
        let off = vec![pay("late", "2026-02-20", 218_342), pay("amt", "2026-02-02", 218_000)];
        assert!(match_payments(&statements, &off).is_empty());
        // A statement without a principal/interest breakdown splits nothing.
        let mut bare = stmt("bare", "2026-01-06", "2026-02-01", (0, 0, 0));
        bare.principal_due_cents = 0;
        bare.interest_due_cents = 0;
        assert!(match_payments(&[bare], &[pay("p", "2026-02-02", 218_342)]).is_empty());
    }
}
