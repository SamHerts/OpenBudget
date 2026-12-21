use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::MortgageStatement;
use crate::error::AppResult;
use crate::services::reports::{compute_mortgage_overview, MortgageOverview};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_mortgages).post(create_mortgage))
        .route("/{id}", delete(delete_mortgage))
}

async fn list_mortgages(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<MortgageOverview>> {
    let overview = compute_mortgage_overview(&state.pool, None).await?;
    Ok(Json(overview))
}

#[derive(Deserialize)]
struct CreateMortgageRequest {
    account_id: Option<String>,
    statement_date: String,
    due_date: Option<String>,
    servicer: String,
    loan_number_last_four: Option<String>,
    unpaid_principal_cents: i64,
    #[serde(default)]
    escrow_balance_cents: i64,
    #[serde(default)]
    interest_rate_millipct: i64,
    #[serde(default)]
    payment_due_cents: i64,
    #[serde(default)]
    principal_due_cents: i64,
    #[serde(default)]
    interest_due_cents: i64,
    #[serde(default)]
    escrow_due_cents: i64,
    #[serde(default)]
    ytd_principal_cents: i64,
    #[serde(default)]
    ytd_interest_cents: i64,
    #[serde(default)]
    ytd_escrow_cents: i64,
    #[serde(default)]
    notes: String,
}

async fn create_mortgage(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateMortgageRequest>,
) -> AppResult<Json<MortgageStatement>> {
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO mortgage_statements (
            id, account_id, statement_date, due_date, servicer, loan_number_last_four,
            unpaid_principal_cents, escrow_balance_cents, interest_rate_millipct,
            payment_due_cents, principal_due_cents, interest_due_cents, escrow_due_cents,
            ytd_principal_cents, ytd_interest_cents, ytd_escrow_cents, notes
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
        "#,
    )
    .bind(&id)
    .bind(&req.account_id)
    .bind(&req.statement_date)
    .bind(&req.due_date)
    .bind(req.servicer.trim())
    .bind(&req.loan_number_last_four)
    .bind(req.unpaid_principal_cents)
    .bind(req.escrow_balance_cents)
    .bind(req.interest_rate_millipct)
    .bind(req.payment_due_cents)
    .bind(req.principal_due_cents)
    .bind(req.interest_due_cents)
    .bind(req.escrow_due_cents)
    .bind(req.ytd_principal_cents)
    .bind(req.ytd_interest_cents)
    .bind(req.ytd_escrow_cents)
    .bind(&req.notes)
    .execute(&state.pool)
    .await?;
    crate::services::mortgage_splits::rebuild(&state.pool).await?;

    let row = sqlx::query_as::<_, MortgageStatement>(
        "SELECT * FROM mortgage_statements WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

async fn delete_mortgage(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let res = delete_row_or_not_found(
        &state.pool,
        "DELETE FROM mortgage_statements WHERE id = ?1",
        &id,
        "Mortgage statement not found",
    )
    .await?;
    // Another statement may now be the unique match for a payment.
    crate::services::mortgage_splits::rebuild(&state.pool).await?;
    Ok(res)
}
