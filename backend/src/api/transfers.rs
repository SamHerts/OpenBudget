use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::services::transfers::{
    self, LinkTarget, MatchSummary, Transfer, TransferCandidate,
};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_transfers).post(link_transfer))
        .route("/auto-match", post(run_auto_match))
        .route("/candidates/{tx_id}", get(list_candidates))
        .route("/{id}", delete(unlink_transfer).patch(update_transfer))
}

#[derive(Deserialize)]
struct ListQuery {
    account_id: Option<String>,
}

async fn list_transfers(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Vec<Transfer>>> {
    let account_id = q.account_id.as_deref().filter(|s| !s.is_empty());
    Ok(Json(transfers::list(&state.pool, account_id).await?))
}

#[derive(Deserialize)]
struct LinkRequest {
    tx_id: String,
    /// The other leg, when it is in the ledger.
    other_tx_id: Option<String>,
    /// The other account, when it has no ledger row for this movement.
    counterparty_account_id: Option<String>,
}

async fn link_transfer(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<LinkRequest>,
) -> AppResult<Json<Transfer>> {
    let target = match (req.other_tx_id, req.counterparty_account_id) {
        (Some(tx), None) => LinkTarget::Transaction(tx),
        (None, Some(acct)) => LinkTarget::Account(acct),
        _ => {
            return Err(AppError::BadRequest(
                "Give exactly one of other_tx_id or counterparty_account_id".to_string(),
            ))
        }
    };
    Ok(Json(transfers::link(&state.pool, &req.tx_id, target).await?))
}

async fn run_auto_match(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<MatchSummary>> {
    Ok(Json(transfers::auto_match(&state.pool).await?))
}

async fn list_candidates(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(tx_id): Path<String>,
) -> AppResult<Json<Vec<TransferCandidate>>> {
    Ok(Json(transfers::candidates(&state.pool, &tx_id).await?))
}

async fn unlink_transfer(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    transfers::unlink(&state.pool, &id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct UpdateTransferRequest {
    kind: String,
}

/// Changes a transfer's kind, e.g. marking a cash move as `borrowing`.
async fn update_transfer(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateTransferRequest>,
) -> AppResult<Json<Transfer>> {
    Ok(Json(transfers::set_kind(&state.pool, &id, &req.kind).await?))
}
