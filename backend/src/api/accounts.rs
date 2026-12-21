use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::{
    default_account_class, default_include_in_cash_flow, Account, BalanceSnapshot,
};
use crate::error::{AppError, AppResult};
use crate::services::reconciliation::{self, AccountDetail, BalanceWarning};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_accounts).post(create_account))
        .route("/check-in", post(bulk_balance_check_in))
        .route("/balance-warnings", get(balance_warnings))
        .route("/{id}/detail", get(account_detail))
        .route("/{id}", get(get_account).patch(update_account).delete(delete_account))
        .route("/{id}/snapshots", get(list_snapshots).post(upsert_snapshot))
}

async fn list_accounts(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<Vec<Account>>> {
    let accounts = sqlx::query_as::<_, Account>(
        "SELECT * FROM accounts ORDER BY is_archived ASC, account_class ASC, account_type ASC, name ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(accounts))
}

async fn get_account(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<Account>> {
    let account = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Account not found".to_string()))?;
    Ok(Json(account))
}

#[derive(Deserialize)]
struct CreateAccountRequest {
    name: String,
    #[serde(default)]
    institution: String,
    account_type: String,
    account_class: Option<String>,
    last_four: Option<String>,
    #[serde(default)]
    current_balance_cents: i64,
    #[serde(default = "default_true")]
    include_in_net_worth: bool,
    /// Defaults by account type (off for investment, retirement and HSA accounts).
    include_in_cash_flow: Option<bool>,
    #[serde(default)]
    notes: String,
}

fn default_true() -> bool {
    true
}

async fn create_account(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateAccountRequest>,
) -> AppResult<Json<Account>> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Account name is required".to_string()));
    }
    let account_class = req
        .account_class
        .unwrap_or_else(|| default_account_class(&req.account_type).to_string());
    let id = Uuid::new_v4().to_string();
    let today = crate::date_util::today_str();

    sqlx::query(
        r#"
        INSERT INTO accounts (
            id, name, institution, account_type, account_class, last_four,
            current_balance_cents, balance_updated_at, include_in_net_worth, notes,
            include_in_cash_flow
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        "#,
    )
    .bind(&id)
    .bind(name)
    .bind(req.institution.trim())
    .bind(&req.account_type)
    .bind(&account_class)
    .bind(req.last_four.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(req.current_balance_cents)
    .bind(&today)
    .bind(if req.include_in_net_worth { 1 } else { 0 })
    .bind(&req.notes)
    .bind(
        req.include_in_cash_flow
            .unwrap_or_else(|| default_include_in_cash_flow(&req.account_type)),
    )
    .execute(&state.pool)
    .await?;

    // Record initial snapshot for Net Worth timeline
    sqlx::query(
        r#"
        INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
        VALUES (?1, ?2, ?3, ?4, 'manual', 'Initial balance')
        "#,
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&id)
    .bind(&today)
    .bind(req.current_balance_cents)
    .execute(&state.pool)
    .await?;

    let account = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(account))
}

#[derive(Deserialize)]
struct UpdateAccountRequest {
    name: Option<String>,
    institution: Option<String>,
    account_type: Option<String>,
    account_class: Option<String>,
    last_four: Option<String>,
    current_balance_cents: Option<i64>,
    include_in_net_worth: Option<bool>,
    include_in_cash_flow: Option<bool>,
    is_archived: Option<bool>,
    notes: Option<String>,
}

async fn update_account(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateAccountRequest>,
) -> AppResult<Json<Account>> {
    let existing = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Account not found".to_string()))?;

    let new_name = req.name.unwrap_or(existing.name);
    let new_inst = req.institution.unwrap_or(existing.institution);
    let new_type = req.account_type.unwrap_or(existing.account_type);
    let new_class = req.account_class.unwrap_or(existing.account_class);
    let new_last4 = req.last_four.or(existing.last_four);
    // Only a balance that actually differs counts as a manual balance update. Clients that echo
    // the stored balance back on an unrelated edit (rename, notes, ...) must not stamp today's
    // date on it: that writes a stale "manual" snapshot that outranks every older-dated
    // statement and blocks later statement imports from updating the current balance.
    let changed_bal = req
        .current_balance_cents
        .filter(|&bal| bal != existing.current_balance_cents);
    let new_bal = changed_bal.unwrap_or(existing.current_balance_cents);
    let new_nw = req
        .include_in_net_worth
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(existing.include_in_net_worth);
    let new_cash_flow = req
        .include_in_cash_flow
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(existing.include_in_cash_flow);
    let new_arch = req
        .is_archived
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(existing.is_archived);
    let new_notes = req.notes.unwrap_or(existing.notes);

    let today = crate::date_util::today_str();
    let bal_updated = if changed_bal.is_some() {
        Some(today.clone())
    } else {
        existing.balance_updated_at
    };

    sqlx::query(
        r#"
        UPDATE accounts
        SET name = ?1, institution = ?2, account_type = ?3, account_class = ?4,
            last_four = ?5, current_balance_cents = ?6, balance_updated_at = ?7,
            include_in_net_worth = ?8, is_archived = ?9, notes = ?10,
            include_in_cash_flow = ?12, updated_at = datetime('now')
        WHERE id = ?11
        "#,
    )
    .bind(&new_name)
    .bind(&new_inst)
    .bind(&new_type)
    .bind(&new_class)
    .bind(&new_last4)
    .bind(new_bal)
    .bind(&bal_updated)
    .bind(new_nw)
    .bind(new_arch)
    .bind(&new_notes)
    .bind(&id)
    .bind(new_cash_flow)
    .execute(&state.pool)
    .await?;

    if let Some(bal) = changed_bal {
        sqlx::query(
            r#"
            INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
            VALUES (?1, ?2, ?3, ?4, 'manual', 'Updated account balance')
            ON CONFLICT(account_id, snapshot_date) DO UPDATE SET balance_cents = excluded.balance_cents
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&id)
        .bind(&today)
        .bind(bal)
        .execute(&state.pool)
        .await?;
    }

    let updated = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(updated))
}

async fn delete_account(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM accounts WHERE id = ?1",
        &id,
        "Account not found",
    )
    .await
}

async fn list_snapshots(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<Vec<BalanceSnapshot>>> {
    let rows = sqlx::query_as::<_, BalanceSnapshot>(
        "SELECT * FROM balance_snapshots WHERE account_id = ?1 ORDER BY snapshot_date DESC",
    )
    .bind(&id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct UpsertSnapshotRequest {
    snapshot_date: String,
    balance_cents: i64,
    #[serde(default)]
    notes: String,
}

async fn upsert_snapshot(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpsertSnapshotRequest>,
) -> AppResult<Json<BalanceSnapshot>> {
    let snapshot_date = crate::date_util::normalize_iso_date(&req.snapshot_date).ok_or_else(|| {
        AppError::BadRequest(format!(
            "Invalid snapshot_date '{}'. Expected YYYY-MM-DD.",
            req.snapshot_date
        ))
    })?;
    let snap_id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
        VALUES (?1, ?2, ?3, ?4, 'manual', ?5)
        ON CONFLICT(account_id, snapshot_date) DO UPDATE SET
            balance_cents = excluded.balance_cents,
            notes = excluded.notes
        "#,
    )
    .bind(&snap_id)
    .bind(&id)
    .bind(&snapshot_date)
    .bind(req.balance_cents)
    .bind(&req.notes)
    .execute(&state.pool)
    .await?;

    // Sync latest snapshot onto accounts table
    let latest: Option<(String, i64)> = sqlx::query_as(
        "SELECT snapshot_date, balance_cents FROM balance_snapshots WHERE account_id = ?1 ORDER BY snapshot_date DESC LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?;
    if let Some((latest_date, latest_bal)) = latest {
        sqlx::query(
            "UPDATE accounts SET current_balance_cents = ?1, balance_updated_at = ?2, updated_at = datetime('now') WHERE id = ?3",
        )
        .bind(latest_bal)
        .bind(&latest_date)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    }

    let snap = sqlx::query_as::<_, BalanceSnapshot>(
        "SELECT * FROM balance_snapshots WHERE account_id = ?1 AND snapshot_date = ?2",
    )
    .bind(&id)
    .bind(&snapshot_date)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(snap))
}

#[derive(Deserialize)]
struct CheckInEntry {
    account_id: String,
    balance_cents: i64,
}

#[derive(Deserialize)]
struct BulkCheckInRequest {
    snapshot_date: Option<String>,
    entries: Vec<CheckInEntry>,
    #[serde(default)]
    notes: String,
}

async fn bulk_balance_check_in(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<BulkCheckInRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let date = match req.snapshot_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => crate::date_util::normalize_iso_date(raw).ok_or_else(|| {
            AppError::BadRequest(format!("Invalid snapshot_date '{raw}'. Expected YYYY-MM-DD."))
        })?,
        None => crate::date_util::today_str(),
    };
    let mut tx = state.pool.begin().await?;

    for entry in &req.entries {
        sqlx::query(
            r#"
            INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
            VALUES (?1, ?2, ?3, ?4, 'check_in', ?5)
            ON CONFLICT(account_id, snapshot_date) DO UPDATE SET
                balance_cents = excluded.balance_cents,
                source = 'check_in',
                notes = excluded.notes
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&entry.account_id)
        .bind(&date)
        .bind(entry.balance_cents)
        .bind(&req.notes)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            UPDATE accounts
            SET current_balance_cents = ?1, balance_updated_at = ?2, updated_at = datetime('now')
            WHERE id = ?3 AND (balance_updated_at IS NULL OR balance_updated_at <= ?2)
            "#,
        )
        .bind(entry.balance_cents)
        .bind(&date)
        .bind(&entry.account_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "updated": req.entries.len(),
        "snapshot_date": date
    })))
}

/// Balance history reconciled against transfers and activity, with the account's transfers.
async fn account_detail(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<AccountDetail>> {
    Ok(Json(reconciliation::account_detail(&state.pool, &id).await?))
}

/// Periods where an account's balance moved more than its recorded activity explains.
async fn balance_warnings(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<Vec<BalanceWarning>>> {
    Ok(Json(reconciliation::all_warnings(&state.pool).await?))
}
