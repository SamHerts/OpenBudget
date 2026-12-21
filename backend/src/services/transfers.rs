//! First-class transfers between accounts.
//!
//! A [`Transfer`] is one movement of money from one account to another. It links the
//! outflow transaction (`from_tx_id`) and the inflow transaction (`to_tx_id`) when both
//! are in the ledger, or records the other account for a single leg when that account has
//! no ledger rows (e.g. checking -> an IRA known only from statement balances).
//!
//! Automatic matching pairs unlinked transfer-flagged outflows and inflows of the exact
//! same amount in different accounts within [`MATCH_WINDOW_DAYS`]. A pair is linked only
//! when each side is the other's unique closest candidate, so recurring same-amount
//! transfers never cross-link by guesswork; anything else is left for manual linking.
//! Pairs the user unlinks are remembered in `transfer_dismissals` and never re-matched.
//!
//! A second pass links deposits and withdrawals read from investment statements to the
//! payment on the other side even when that payment was not flagged as a transfer, as
//! long as its description names the investment account's institution.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

/// Maximum distance in days between the two legs of an automatically matched transfer.
pub const MATCH_WINDOW_DAYS: i64 = 5;
/// Wider window for the candidates offered when linking by hand.
pub const CANDIDATE_WINDOW_DAYS: i64 = 10;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Transfer {
    pub id: String,
    pub from_account_id: String,
    pub from_account_name: String,
    pub to_account_id: String,
    pub to_account_name: String,
    pub amount_cents: i64,
    pub transfer_date: String,
    pub kind: String,
    pub from_tx_id: Option<String>,
    pub to_tx_id: Option<String>,
    pub match_source: String,
    pub notes: String,
    pub created_at: String,
}

const TRANSFER_SELECT: &str = r#"
    SELECT tr.id, tr.from_account_id, fa.name AS from_account_name,
           tr.to_account_id, ta.name AS to_account_name,
           tr.amount_cents, tr.transfer_date, tr.kind, tr.from_tx_id, tr.to_tx_id,
           tr.match_source, tr.notes, tr.created_at
    FROM transfers tr
    JOIN accounts fa ON fa.id = tr.from_account_id
    JOIN accounts ta ON ta.id = tr.to_account_id
"#;

#[derive(Debug, Clone, Serialize, Default)]
pub struct MatchSummary {
    /// Pairs linked by this run.
    pub linked: usize,
    /// Unlinked transfer outflows that still have more than one possible counterpart.
    pub ambiguous: usize,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TransferCandidate {
    pub id: String,
    pub account_id: String,
    pub account_name: String,
    pub tx_date: String,
    pub merchant: String,
    pub amount_cents: i64,
    pub is_transfer: i64,
    pub day_distance: i64,
}

fn is_investment_type(account_type: &str) -> bool {
    matches!(account_type, "investment" | "retirement" | "hsa")
}

/// Classifies a movement by the two account types involved.
pub fn transfer_kind(from_type: &str, from_class: &str, to_type: &str, to_class: &str) -> &'static str {
    let from_liability = from_class == "liability";
    if !from_liability && to_type == "credit_card" {
        return "card_payment";
    }
    if !from_liability && matches!(to_type, "loan" | "mortgage") {
        return "loan_payment";
    }
    if from_liability || to_class == "liability" {
        // Balance transfers, cash advances and other debt-to-debt moves.
        return "internal";
    }
    match (is_investment_type(from_type), is_investment_type(to_type)) {
        (false, true) => "contribution",
        (true, false) => "withdrawal",
        _ => "internal",
    }
}

#[derive(Debug, Clone, FromRow)]
struct LegRow {
    id: String,
    account_id: String,
    tx_date: String,
    amount_cents: i64,
}

/// For each key, the single candidate at the smallest distance, or `None` when several
/// candidates tie at that distance.
pub(crate) fn unique_closest(
    pairs: impl Iterator<Item = (usize, usize, i64)>,
) -> HashMap<usize, Option<usize>> {
    let mut best: HashMap<usize, (i64, Option<usize>)> = HashMap::new();
    for (key, other, d) in pairs {
        match best.get_mut(&key) {
            None => {
                best.insert(key, (d, Some(other)));
            }
            Some(entry) if d < entry.0 => *entry = (d, Some(other)),
            Some(entry) if d == entry.0 => entry.1 = None,
            Some(_) => {}
        }
    }
    best.into_iter().map(|(k, (_, o))| (k, o)).collect()
}

#[derive(Clone)]
struct Leg {
    id: String,
    account_id: String,
    date: NaiveDate,
    /// Pass 2 only: the institution keyword both legs must share.
    group: Option<String>,
    /// Pass 2 only: an unflagged leg that linking would mark as a transfer.
    promotable: bool,
}

async fn account_kinds(
    db: &mut sqlx::SqliteConnection,
) -> AppResult<HashMap<String, (String, String)>> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, account_type, account_class FROM accounts")
            .fetch_all(&mut *db)
            .await?;
    Ok(rows.into_iter().map(|(id, t, c)| (id, (t, c))).collect())
}

fn kind_for(
    kinds: &HashMap<String, (String, String)>,
    from_account_id: &str,
    to_account_id: &str,
) -> &'static str {
    match (kinds.get(from_account_id), kinds.get(to_account_id)) {
        (Some((ft, fc)), Some((tt, tc))) => transfer_kind(ft, fc, tt, tc),
        _ => "internal",
    }
}

pub const TRANSFER_KINDS: [&str; 6] =
    ["internal", "card_payment", "loan_payment", "contribution", "withdrawal", "borrowing"];

/// Re-labels new transfers whose legs describe borrowed money ("Instant transfer from M1
/// Borrow", "Margin loan") as `borrowing`. Only automatic account-type kinds that a loan
/// draw would otherwise get (`internal`, `withdrawal`) are changed.
async fn refine_borrowing_kinds(db: &mut sqlx::SqliteConnection, ids: &[String]) -> AppResult<()> {
    for id in ids {
        sqlx::query(
            r#"
            UPDATE transfers SET kind = 'borrowing'
            WHERE id = ?1 AND kind IN ('internal', 'withdrawal')
              AND EXISTS (
                  SELECT 1 FROM transactions t
                  WHERE t.id IN (transfers.from_tx_id, transfers.to_tx_id)
                    AND (lower(t.merchant || ' ' || COALESCE(t.raw_description, '')) LIKE '%borrow%'
                         OR lower(t.merchant || ' ' || COALESCE(t.raw_description, '')) LIKE '%margin loan%')
              )
            "#,
        )
        .bind(id)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Changes a transfer's kind (e.g. marks a cash move as `borrowing`).
pub async fn set_kind(pool: &SqlitePool, transfer_id: &str, kind: &str) -> AppResult<Transfer> {
    if !TRANSFER_KINDS.contains(&kind) {
        return Err(AppError::BadRequest(format!(
            "Unknown transfer kind '{kind}'; expected one of {}",
            TRANSFER_KINDS.join(", ")
        )));
    }
    let res = sqlx::query("UPDATE transfers SET kind = ?1 WHERE id = ?2")
        .bind(kind)
        .bind(transfer_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Transfer not found".to_string()));
    }
    get(pool, transfer_id).await
}

/// Links every unambiguous pair of unlinked transfer legs. Idempotent: re-running it only
/// links pairs that became unambiguous since the last run.
pub async fn auto_match(pool: &SqlitePool) -> AppResult<MatchSummary> {
    let mut tx = pool.begin().await?;
    let summary = auto_match_in(&mut tx).await?;
    // A newly linked mortgage payment leaves spending whole, so its split goes.
    crate::services::mortgage_splits::rebuild_in(&mut tx).await?;
    tx.commit().await?;
    Ok(summary)
}

/// Pairs outflows with inflows of the same amount: each linked pair is in different
/// accounts, within [`MATCH_WINDOW_DAYS`], not dismissed, and each side is the other's
/// unique closest candidate. Returns the pairs and the count of legs left ambiguous.
fn pair_up(
    outflows: HashMap<i64, Vec<Leg>>,
    mut inflows: HashMap<i64, Vec<Leg>>,
    dismissed: &HashSet<(String, String)>,
) -> (Vec<(Leg, Leg, i64)>, usize) {
    let mut links: Vec<(Leg, Leg, i64)> = Vec::new();
    let mut ambiguous = 0usize;

    for (amount, mut outs) in outflows {
        let Some(mut ins) = inflows.remove(&amount) else {
            continue;
        };
        loop {
            // day distance for every admissible (outflow, inflow) pair
            let mut pairs: Vec<(usize, usize, i64)> = Vec::new();
            for (oi, o) in outs.iter().enumerate() {
                for (ii, i) in ins.iter().enumerate() {
                    if o.account_id == i.account_id
                        || o.group != i.group
                        || (o.group.is_some() && o.promotable == i.promotable)
                        || dismissed.contains(&(o.id.clone(), i.id.clone()))
                    {
                        continue;
                    }
                    let d = (o.date - i.date).num_days().abs();
                    if d <= MATCH_WINDOW_DAYS {
                        pairs.push((oi, ii, d));
                    }
                }
            }
            // Each side's unique closest candidate; a tie at the minimum distance is ambiguous.
            let best_out = unique_closest(pairs.iter().map(|&(oi, ii, d)| (oi, ii, d)));
            let best_in = unique_closest(pairs.iter().map(|&(oi, ii, d)| (ii, oi, d)));
            let mut chosen: Vec<(usize, usize)> = best_out
                .iter()
                .filter_map(|(&oi, b)| {
                    let ii = (*b)?;
                    (best_in.get(&ii) == Some(&Some(oi))).then_some((oi, ii))
                })
                .collect();
            if chosen.is_empty() {
                ambiguous += best_out.len();
                break;
            }
            // Remove from the back so earlier indices stay valid.
            chosen.sort_unstable_by(|a, b| b.0.cmp(&a.0));
            let mut in_idx: Vec<usize> = chosen.iter().map(|c| c.1).collect();
            in_idx.sort_unstable_by(|a, b| b.cmp(a));
            let mut taken_in: HashMap<usize, Leg> = HashMap::new();
            for ii in in_idx {
                taken_in.insert(ii, ins.remove(ii));
            }
            for (oi, ii) in chosen {
                let o = outs.remove(oi);
                let i = taken_in.remove(&ii).expect("inflow taken once");
                links.push((o, i, amount));
            }
        }
    }
    (links, ambiguous)
}

fn bucket(rows: Vec<(LegRow, Option<String>, bool)>) -> (HashMap<i64, Vec<Leg>>, HashMap<i64, Vec<Leg>>) {
    let mut outflows: HashMap<i64, Vec<Leg>> = HashMap::new();
    let mut inflows: HashMap<i64, Vec<Leg>> = HashMap::new();
    for (r, group, promotable) in rows {
        let Ok(date) = NaiveDate::parse_from_str(&r.tx_date, "%Y-%m-%d") else {
            continue;
        };
        let leg = Leg { id: r.id, account_id: r.account_id, date, group, promotable };
        if r.amount_cents < 0 {
            outflows.entry(-r.amount_cents).or_default().push(leg);
        } else {
            inflows.entry(r.amount_cents).or_default().push(leg);
        }
    }
    (outflows, inflows)
}

/// The word an account's institution goes by in other banks' descriptions: the first
/// word of its institution name ("M1 Finance" -> "m1", "Ally Bank" -> "ally").
fn institution_keyword(institution: &str) -> Option<String> {
    let word = institution.split_whitespace().next()?.to_lowercase();
    (word.len() >= 2 && word.chars().all(|c| c.is_ascii_alphanumeric())).then_some(word)
}

fn mentions_word(haystack: &str, word: &str) -> bool {
    haystack
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

#[derive(Debug, FromRow)]
struct CounterpartRow {
    id: String,
    account_id: String,
    tx_date: String,
    amount_cents: i64,
    text: String,
}

/// [`auto_match`] inside a caller's transaction (e.g. a document commit).
///
/// Pass 1 pairs legs that are both flagged as transfers. Pass 2 handles money moved into
/// or out of an account kept out of cash flow (an IRA or brokerage account whose deposits
/// come from its statements): such a leg may pair with an *unflagged* leg in a cash-flow
/// account whose description names the account's institution as a whole word (e.g. a
/// checking debit "ACH:M1 FINANCE" for an M1 IRA deposit). Linking marks that leg as a
/// transfer, and unlinking restores it.
pub async fn auto_match_in(db: &mut sqlx::SqliteConnection) -> AppResult<MatchSummary> {
    let rows: Vec<LegRow> = sqlx::query_as(
        r#"
        SELECT t.id, t.account_id, t.tx_date, t.amount_cents
        FROM transactions t
        WHERE t.is_transfer = 1
          AND t.amount_cents <> 0
          AND NOT EXISTS (
              SELECT 1 FROM transfers tr WHERE tr.from_tx_id = t.id OR tr.to_tx_id = t.id
          )
        "#,
    )
    .fetch_all(&mut *db)
    .await?;

    let dismissed: HashSet<(String, String)> =
        sqlx::query_as::<_, (String, String)>("SELECT from_tx_id, to_tx_id FROM transfer_dismissals")
            .fetch_all(&mut *db)
            .await?
            .into_iter()
            .collect();

    let (outflows, inflows) = bucket(rows.iter().cloned().map(|r| (r, None, false)).collect());
    let (mut links, ambiguous) = pair_up(outflows, inflows, &dismissed);

    // Pass 2: flagged legs still unlinked in accounts kept out of cash flow.
    let linked_ids: HashSet<&str> =
        links.iter().flat_map(|(o, i, _)| [o.id.as_str(), i.id.as_str()]).collect();
    let account_keywords: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT id, institution FROM accounts WHERE include_in_cash_flow = 0",
    )
    .fetch_all(&mut *db)
    .await?
    .into_iter()
    .filter_map(|(id, inst)| institution_keyword(&inst).map(|k| (id, k)))
    .collect();
    let anchors: Vec<(LegRow, Option<String>, bool)> = rows
        .into_iter()
        .filter(|r| !linked_ids.contains(r.id.as_str()))
        .filter_map(|r| {
            let kw = account_keywords.get(&r.account_id)?.clone();
            Some((r, Some(kw), false))
        })
        .collect();
    let mut promoted: HashSet<String> = HashSet::new();
    if !anchors.is_empty() {
        let keywords: HashSet<String> = anchors.iter().filter_map(|a| a.1.clone()).collect();
        let counterparts: Vec<CounterpartRow> = sqlx::query_as(
            r#"
            SELECT t.id, t.account_id, t.tx_date, t.amount_cents,
                   t.merchant || ' ' || COALESCE(t.raw_description, '') AS text
            FROM transactions t
            JOIN accounts a ON a.id = t.account_id
            WHERE t.is_transfer = 0
              AND t.amount_cents <> 0
              AND a.include_in_cash_flow = 1
              AND NOT EXISTS (
                  SELECT 1 FROM transfers tr WHERE tr.from_tx_id = t.id OR tr.to_tx_id = t.id
              )
            "#,
        )
        .fetch_all(&mut *db)
        .await?;
        let mut legs = anchors;
        for c in counterparts {
            // A description naming two institutions' keywords is ambiguous; skip it.
            let mut hits = keywords.iter().filter(|k| mentions_word(&c.text, k));
            let (Some(kw), None) = (hits.next(), hits.next()) else {
                continue;
            };
            let kw = (*kw).clone();
            legs.push((
                LegRow { id: c.id, account_id: c.account_id, tx_date: c.tx_date, amount_cents: c.amount_cents },
                Some(kw),
                true,
            ));
        }
        let (outflows, inflows) = bucket(legs);
        let (pass2, _) = pair_up(outflows, inflows, &dismissed);
        for (o, i, _) in &pass2 {
            for leg in [o, i] {
                if leg.promotable {
                    promoted.insert(leg.id.clone());
                }
            }
        }
        links.extend(pass2);
    }

    let kinds = account_kinds(db).await?;
    let mut new_ids = Vec::with_capacity(links.len());
    for (o, i, amount) in &links {
        let kind = kind_for(&kinds, &o.account_id, &i.account_id);
        let id = Uuid::new_v4().to_string();
        new_ids.push(id.clone());
        sqlx::query(
            r#"
            INSERT INTO transfers (id, from_account_id, to_account_id, amount_cents, transfer_date,
                                   kind, from_tx_id, to_tx_id, match_source,
                                   from_promoted, to_promoted)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'auto', ?9, ?10)
            "#,
        )
        .bind(&id)
        .bind(&o.account_id)
        .bind(&i.account_id)
        .bind(amount)
        .bind(o.date.format("%Y-%m-%d").to_string())
        .bind(kind)
        .bind(&o.id)
        .bind(&i.id)
        .bind(promoted.contains(&o.id))
        .bind(promoted.contains(&i.id))
        .execute(&mut *db)
        .await?;
    }
    for id in &promoted {
        sqlx::query("UPDATE transactions SET is_transfer = 1, updated_at = datetime('now') WHERE id = ?1")
            .bind(id)
            .execute(&mut *db)
            .await?;
    }
    refine_borrowing_kinds(db, &new_ids).await?;

    Ok(MatchSummary { linked: links.len(), ambiguous })
}

#[derive(Debug, FromRow)]
struct TxLegInfo {
    id: String,
    account_id: String,
    tx_date: String,
    amount_cents: i64,
}

async fn load_leg(db: &mut sqlx::SqliteConnection, id: &str) -> AppResult<TxLegInfo> {
    sqlx::query_as::<_, TxLegInfo>(
        "SELECT id, account_id, tx_date, amount_cents FROM transactions WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *db)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Transaction {id} not found")))
}

async fn ensure_unlinked(db: &mut sqlx::SqliteConnection, tx_id: &str) -> AppResult<()> {
    let linked: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM transfers WHERE from_tx_id = ?1 OR to_tx_id = ?1",
    )
    .bind(tx_id)
    .fetch_optional(&mut *db)
    .await?;
    if linked.is_some() {
        return Err(AppError::Conflict(
            "Transaction is already part of a transfer; unlink it first".to_string(),
        ));
    }
    Ok(())
}

pub enum LinkTarget {
    /// The other leg, already in the ledger.
    Transaction(String),
    /// The other account, which has no ledger row for this movement.
    Account(String),
}

/// Links a transaction to its other leg or to the other account. Both legs become
/// transfers (hidden from income and spending).
pub async fn link(pool: &SqlitePool, tx_id: &str, target: LinkTarget) -> AppResult<Transfer> {
    let mut db = pool.begin().await?;
    let leg = load_leg(&mut db, tx_id).await?;
    if leg.amount_cents == 0 {
        return Err(AppError::BadRequest("A $0.00 transaction cannot be a transfer".to_string()));
    }
    ensure_unlinked(&mut db, &leg.id).await?;
    let amount = leg.amount_cents.abs();

    let (from_account, to_account, from_tx, to_tx, date) = match target {
        LinkTarget::Transaction(other_id) => {
            let other = load_leg(&mut db, &other_id).await?;
            if other.id == leg.id {
                return Err(AppError::BadRequest("A transaction cannot be linked to itself".to_string()));
            }
            if other.account_id == leg.account_id {
                return Err(AppError::BadRequest(
                    "Both legs of a transfer cannot be in the same account".to_string(),
                ));
            }
            if other.amount_cents != -leg.amount_cents {
                return Err(AppError::BadRequest(
                    "Transfer legs must be equal and opposite amounts".to_string(),
                ));
            }
            ensure_unlinked(&mut db, &other.id).await?;
            let (out, inn) = if leg.amount_cents < 0 { (leg, other) } else { (other, leg) };
            sqlx::query("DELETE FROM transfer_dismissals WHERE from_tx_id = ?1 AND to_tx_id = ?2")
                .bind(&out.id)
                .bind(&inn.id)
                .execute(&mut *db)
                .await?;
            (out.account_id, inn.account_id, Some(out.id), Some(inn.id), out.tx_date)
        }
        LinkTarget::Account(account_id) => {
            let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM accounts WHERE id = ?1")
                .bind(&account_id)
                .fetch_optional(&mut *db)
                .await?;
            if exists.is_none() {
                return Err(AppError::NotFound("Account not found".to_string()));
            }
            if account_id == leg.account_id {
                return Err(AppError::BadRequest(
                    "Choose a different account than the transaction's own".to_string(),
                ));
            }
            if leg.amount_cents < 0 {
                (leg.account_id, account_id, Some(leg.id), None, leg.tx_date)
            } else {
                (account_id, leg.account_id, None, Some(leg.id), leg.tx_date)
            }
        }
    };

    let kinds = account_kinds(&mut db).await?;
    let kind = kind_for(&kinds, &from_account, &to_account);
    let id = Uuid::new_v4().to_string();
    let mut promoted = [false, false];
    for (slot, leg_id) in [&from_tx, &to_tx].into_iter().enumerate() {
        if let Some(leg_id) = leg_id {
            let (flag,): (i64,) = sqlx::query_as("SELECT is_transfer FROM transactions WHERE id = ?1")
                .bind(leg_id)
                .fetch_one(&mut *db)
                .await?;
            promoted[slot] = flag == 0;
        }
    }
    sqlx::query(
        r#"
        INSERT INTO transfers (id, from_account_id, to_account_id, amount_cents, transfer_date,
                               kind, from_tx_id, to_tx_id, match_source,
                               from_promoted, to_promoted)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'manual', ?9, ?10)
        "#,
    )
    .bind(&id)
    .bind(&from_account)
    .bind(&to_account)
    .bind(amount)
    .bind(&date)
    .bind(kind)
    .bind(&from_tx)
    .bind(&to_tx)
    .bind(promoted[0])
    .bind(promoted[1])
    .execute(&mut *db)
    .await?;

    for leg_id in [&from_tx, &to_tx].into_iter().flatten() {
        sqlx::query(
            "UPDATE transactions SET is_transfer = 1, updated_at = datetime('now') WHERE id = ?1 AND is_transfer = 0",
        )
        .bind(leg_id)
        .execute(&mut *db)
        .await?;
    }
    refine_borrowing_kinds(&mut db, std::slice::from_ref(&id)).await?;
    crate::services::mortgage_splits::rebuild_in(&mut db).await?;

    db.commit().await?;
    get(pool, &id).await
}

/// Removes a transfer link. A leg that was already a transfer before it was linked stays
/// one; a leg the link itself marked as a transfer goes back to counting as income or
/// spending. A two-leg pair is remembered so automatic matching does not link it again.
pub async fn unlink(pool: &SqlitePool, transfer_id: &str) -> AppResult<()> {
    let mut db = pool.begin().await?;
    #[allow(clippy::type_complexity)]
    let legs: Option<(Option<String>, Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT from_tx_id, to_tx_id, from_promoted, to_promoted FROM transfers WHERE id = ?1",
    )
    .bind(transfer_id)
    .fetch_optional(&mut *db)
    .await?;
    let Some((from_tx, to_tx, from_promoted, to_promoted)) = legs else {
        return Err(AppError::NotFound("Transfer not found".to_string()));
    };
    if let (Some(f), Some(t)) = (&from_tx, &to_tx) {
        sqlx::query("INSERT OR IGNORE INTO transfer_dismissals (from_tx_id, to_tx_id) VALUES (?1, ?2)")
            .bind(f)
            .bind(t)
            .execute(&mut *db)
            .await?;
    }
    sqlx::query("DELETE FROM transfers WHERE id = ?1")
        .bind(transfer_id)
        .execute(&mut *db)
        .await?;
    for (leg, was_promoted) in [(&from_tx, from_promoted), (&to_tx, to_promoted)] {
        if let (Some(id), 1) = (leg, was_promoted) {
            sqlx::query("UPDATE transactions SET is_transfer = 0, updated_at = datetime('now') WHERE id = ?1")
                .bind(id)
                .execute(&mut *db)
                .await?;
        }
    }
    // A mortgage payment that counts as spending again gets its split back.
    crate::services::mortgage_splits::rebuild_in(&mut db).await?;
    db.commit().await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, transfer_id: &str) -> AppResult<Transfer> {
    sqlx::query_as::<_, Transfer>(&format!("{TRANSFER_SELECT} WHERE tr.id = ?1"))
        .bind(transfer_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Transfer not found".to_string()))
}

/// Transfers touching `account_id` (either side), newest first; all transfers when `None`.
pub async fn list(pool: &SqlitePool, account_id: Option<&str>) -> AppResult<Vec<Transfer>> {
    Ok(sqlx::query_as::<_, Transfer>(&format!(
        "{TRANSFER_SELECT}
         WHERE (?1 IS NULL OR tr.from_account_id = ?1 OR tr.to_account_id = ?1)
         ORDER BY tr.transfer_date DESC, tr.created_at DESC"
    ))
    .bind(account_id)
    .fetch_all(pool)
    .await?)
}

/// Unlinked transactions that could be the other leg of `tx_id`: the exact opposite amount
/// in another account within [`CANDIDATE_WINDOW_DAYS`], closest first.
pub async fn candidates(pool: &SqlitePool, tx_id: &str) -> AppResult<Vec<TransferCandidate>> {
    let mut conn = pool.acquire().await?;
    let leg = load_leg(&mut conn, tx_id).await?;
    Ok(sqlx::query_as::<_, TransferCandidate>(
        r#"
        SELECT t.id, t.account_id, a.name AS account_name, t.tx_date, t.merchant,
               t.amount_cents, t.is_transfer,
               CAST(ABS(julianday(t.tx_date) - julianday(?3)) AS INTEGER) AS day_distance
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        WHERE t.amount_cents = -?2
          AND t.account_id <> ?4
          AND t.id <> ?1
          AND ABS(julianday(t.tx_date) - julianday(?3)) <= ?5
          AND NOT EXISTS (
              SELECT 1 FROM transfers tr WHERE tr.from_tx_id = t.id OR tr.to_tx_id = t.id
          )
        ORDER BY day_distance ASC, t.is_transfer DESC, t.tx_date ASC
        LIMIT 20
        "#,
    )
    .bind(&leg.id)
    .bind(leg.amount_cents)
    .bind(&leg.tx_date)
    .bind(&leg.account_id)
    .bind(CANDIDATE_WINDOW_DAYS)
    .fetch_all(&mut *conn)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::transfer_kind;

    #[test]
    fn kinds_follow_account_types() {
        assert_eq!(transfer_kind("checking", "asset", "credit_card", "liability"), "card_payment");
        assert_eq!(transfer_kind("checking", "asset", "mortgage", "liability"), "loan_payment");
        assert_eq!(transfer_kind("credit_card", "liability", "credit_card", "liability"), "internal");
        assert_eq!(transfer_kind("checking", "asset", "savings", "asset"), "internal");
        assert_eq!(transfer_kind("checking", "asset", "retirement", "asset"), "contribution");
        assert_eq!(transfer_kind("savings", "asset", "investment", "asset"), "contribution");
        assert_eq!(transfer_kind("retirement", "asset", "checking", "asset"), "withdrawal");
        assert_eq!(transfer_kind("investment", "asset", "retirement", "asset"), "internal");
    }
}
