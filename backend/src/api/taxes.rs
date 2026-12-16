use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::{TaxReturn, W2Form};
use crate::error::{AppError, AppResult};
use crate::services::reports::{compute_taxes_overview, TaxesOverviewResponse};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/overview", get(taxes_overview))
        .route("/w2", post(create_w2))
        .route("/w2/{id}", delete(delete_w2))
        .route("/returns", post(upsert_tax_return))
        .route("/returns/{id}", delete(delete_tax_return))
}

async fn taxes_overview(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<TaxesOverviewResponse>> {
    let overview = compute_taxes_overview(&state.pool).await?;
    Ok(Json(overview))
}

#[derive(Deserialize)]
struct CreateW2Request {
    tax_year: i64,
    employer: String,
    #[serde(default)]
    employee_name: String,
    #[serde(default)]
    box1_wages_cents: i64,
    #[serde(default)]
    box2_fed_tax_cents: i64,
    #[serde(default)]
    box3_ss_wages_cents: i64,
    #[serde(default)]
    box4_ss_tax_cents: i64,
    #[serde(default)]
    box5_medicare_wages_cents: i64,
    #[serde(default)]
    box6_medicare_tax_cents: i64,
    #[serde(default)]
    box12_401k_trad_cents: i64,
    #[serde(default)]
    box12_401k_roth_cents: i64,
    #[serde(default)]
    box12_hsa_cents: i64,
    #[serde(default)]
    box12_health_cents: i64,
    #[serde(default)]
    box16_state_wages_cents: i64,
    #[serde(default)]
    box17_state_tax_cents: i64,
    #[serde(default)]
    state_code: String,
    #[serde(default)]
    notes: String,
}

async fn create_w2(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateW2Request>,
) -> AppResult<Json<W2Form>> {
    if req.employer.trim().is_empty() {
        return Err(AppError::BadRequest("Employer name is required".to_string()));
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO w2_forms (
            id, tax_year, employer, employee_name,
            box1_wages_cents, box2_fed_tax_cents, box3_ss_wages_cents, box4_ss_tax_cents,
            box5_medicare_wages_cents, box6_medicare_tax_cents,
            box12_401k_trad_cents, box12_401k_roth_cents, box12_hsa_cents, box12_health_cents,
            box16_state_wages_cents, box17_state_tax_cents, state_code, notes
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
        "#,
    )
    .bind(&id)
    .bind(req.tax_year)
    .bind(req.employer.trim())
    .bind(req.employee_name.trim())
    .bind(req.box1_wages_cents)
    .bind(req.box2_fed_tax_cents)
    .bind(req.box3_ss_wages_cents)
    .bind(req.box4_ss_tax_cents)
    .bind(req.box5_medicare_wages_cents)
    .bind(req.box6_medicare_tax_cents)
    .bind(req.box12_401k_trad_cents)
    .bind(req.box12_401k_roth_cents)
    .bind(req.box12_hsa_cents)
    .bind(req.box12_health_cents)
    .bind(req.box16_state_wages_cents)
    .bind(req.box17_state_tax_cents)
    .bind(req.state_code.trim())
    .bind(&req.notes)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, W2Form>("SELECT * FROM w2_forms WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

async fn delete_w2(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM w2_forms WHERE id = ?1",
        &id,
        "W-2 form not found",
    )
    .await
}

#[derive(Deserialize)]
struct UpsertReturnRequest {
    tax_year: i64,
    #[serde(default = "default_filing_status")]
    filing_status: String,
    #[serde(default)]
    total_income_cents: i64,
    #[serde(default)]
    agi_cents: i64,
    #[serde(default = "default_ded_type")]
    deduction_type: String,
    #[serde(default)]
    deduction_cents: i64,
    #[serde(default)]
    taxable_income_cents: i64,
    #[serde(default)]
    total_tax_cents: i64,
    #[serde(default)]
    total_payments_cents: i64,
    #[serde(default)]
    refund_cents: i64,
    #[serde(default)]
    amount_owed_cents: i64,
    #[serde(default)]
    state_tax_cents: i64,
    #[serde(default)]
    notes: String,
}

fn default_filing_status() -> String {
    "married_filing_jointly".to_string()
}
fn default_ded_type() -> String {
    "standard".to_string()
}

async fn upsert_tax_return(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<UpsertReturnRequest>,
) -> AppResult<Json<TaxReturn>> {
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO tax_returns (
            id, tax_year, filing_status, total_income_cents, agi_cents,
            deduction_type, deduction_cents, taxable_income_cents,
            total_tax_cents, total_payments_cents, refund_cents, amount_owed_cents,
            state_tax_cents, notes
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(tax_year) DO UPDATE SET
            filing_status = excluded.filing_status,
            total_income_cents = excluded.total_income_cents,
            agi_cents = excluded.agi_cents,
            deduction_type = excluded.deduction_type,
            deduction_cents = excluded.deduction_cents,
            taxable_income_cents = excluded.taxable_income_cents,
            total_tax_cents = excluded.total_tax_cents,
            total_payments_cents = excluded.total_payments_cents,
            refund_cents = excluded.refund_cents,
            amount_owed_cents = excluded.amount_owed_cents,
            state_tax_cents = excluded.state_tax_cents,
            notes = excluded.notes
        "#,
    )
    .bind(&id)
    .bind(req.tax_year)
    .bind(&req.filing_status)
    .bind(req.total_income_cents)
    .bind(req.agi_cents)
    .bind(&req.deduction_type)
    .bind(req.deduction_cents)
    .bind(req.taxable_income_cents)
    .bind(req.total_tax_cents)
    .bind(req.total_payments_cents)
    .bind(req.refund_cents)
    .bind(req.amount_owed_cents)
    .bind(req.state_tax_cents)
    .bind(&req.notes)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, TaxReturn>("SELECT * FROM tax_returns WHERE tax_year = ?1")
        .bind(req.tax_year)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

async fn delete_tax_return(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM tax_returns WHERE id = ?1",
        &id,
        "Tax return not found",
    )
    .await
}
