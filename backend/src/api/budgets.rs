use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::services::budgets::{compute_budget_month, BudgetMonthResponse};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/month", get(get_budget_month))
}

#[derive(Deserialize)]
struct BudgetMonthQuery {
    month: Option<String>,
}

async fn get_budget_month(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<BudgetMonthQuery>,
) -> AppResult<Json<BudgetMonthResponse>> {
    let month = q
        .month
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(crate::date_util::current_ym);
    let res = compute_budget_month(&state.pool, month.trim(), crate::date_util::today()).await?;
    Ok(Json(res))
}
