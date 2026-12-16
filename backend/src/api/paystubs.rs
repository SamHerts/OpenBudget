use axum::extract::{Path, Query, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use chrono::{Datelike, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::Paystub;
use crate::error::{AppError, AppResult};
use crate::services::reports::{compute_paystub_ytd_summary, PaystubYtdSummary};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_paystubs).post(create_paystub))
        .route("/summary", get(paystubs_summary))
        .route("/{id}", delete(delete_paystub))
}

#[derive(Deserialize)]
struct YearQuery {
    year: Option<i32>,
}

async fn list_paystubs(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<Vec<Paystub>>> {
    let year_prefix = q.year.map(|y| format!("{y:04}"));
    let rows = sqlx::query_as::<_, Paystub>(
        r#"
        SELECT * FROM paystubs
        WHERE (?1 IS NULL OR substr(pay_date, 1, 4) = ?1)
        ORDER BY pay_date DESC, created_at DESC
        "#,
    )
    .bind(&year_prefix)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn paystubs_summary(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<YearQuery>,
) -> AppResult<Json<PaystubYtdSummary>> {
    let year = q.year.unwrap_or_else(|| Utc::now().year());
    let summary = compute_paystub_ytd_summary(&state.pool, year).await?;
    Ok(Json(summary))
}

#[derive(Deserialize)]
struct CreatePaystubRequest {
    pay_date: String,
    period_start: Option<String>,
    period_end: Option<String>,
    employer: String,
    gross_pay_cents: i64,
    net_pay_cents: i64,
    #[serde(default)]
    federal_tax_cents: i64,
    #[serde(default)]
    state_tax_cents: i64,
    #[serde(default)]
    fica_tax_cents: i64,
    #[serde(default)]
    medicare_tax_cents: i64,
    #[serde(default)]
    retirement_401k_cents: i64,
    #[serde(default)]
    hsa_cents: i64,
    #[serde(default)]
    health_insurance_cents: i64,
    #[serde(default)]
    other_pretax_cents: i64,
    #[serde(default)]
    post_tax_deductions_cents: i64,
    #[serde(default)]
    employer_match_cents: i64,
    deposit_account_id: Option<String>,
    retirement_account_id: Option<String>,
    hsa_account_id: Option<String>,
    #[serde(default)]
    notes: String,
}

async fn create_paystub(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreatePaystubRequest>,
) -> AppResult<Json<Paystub>> {
    if req.employer.trim().is_empty() {
        return Err(AppError::BadRequest("Employer is required".to_string()));
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO paystubs (
            id, pay_date, period_start, period_end, employer,
            gross_pay_cents, net_pay_cents, federal_tax_cents, state_tax_cents,
            fica_tax_cents, medicare_tax_cents, retirement_401k_cents, hsa_cents,
            health_insurance_cents, other_pretax_cents, post_tax_deductions_cents,
            employer_match_cents, deposit_account_id, retirement_account_id, hsa_account_id, notes
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
        "#,
    )
    .bind(&id)
    .bind(&req.pay_date)
    .bind(&req.period_start)
    .bind(&req.period_end)
    .bind(req.employer.trim())
    .bind(req.gross_pay_cents)
    .bind(req.net_pay_cents)
    .bind(req.federal_tax_cents)
    .bind(req.state_tax_cents)
    .bind(req.fica_tax_cents)
    .bind(req.medicare_tax_cents)
    .bind(req.retirement_401k_cents)
    .bind(req.hsa_cents)
    .bind(req.health_insurance_cents)
    .bind(req.other_pretax_cents)
    .bind(req.post_tax_deductions_cents)
    .bind(req.employer_match_cents)
    .bind(&req.deposit_account_id)
    .bind(&req.retirement_account_id)
    .bind(&req.hsa_account_id)
    .bind(&req.notes)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, Paystub>("SELECT * FROM paystubs WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

async fn delete_paystub(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM paystubs WHERE id = ?1",
        &id,
        "Paystub not found",
    )
    .await
}
