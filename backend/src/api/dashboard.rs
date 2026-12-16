use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::api::OverviewQuery;
use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::services::analytics::{
    compute_dashboard_overview, compute_net_worth_history, MonthlyDashboardOverview, NetWorthPoint,
};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/overview", get(monthly_overview))
        .route("/net-worth", get(net_worth_history))
}

async fn monthly_overview(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<OverviewQuery>,
) -> AppResult<Json<MonthlyDashboardOverview>> {
    let req = q.into_request()?;
    let data = compute_dashboard_overview(&state.pool, &req).await?;
    Ok(Json(data))
}

#[derive(Deserialize)]
struct NetWorthQuery {
    months: Option<i32>,
}

async fn net_worth_history(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<NetWorthQuery>,
) -> AppResult<Json<Vec<NetWorthPoint>>> {
    let months = match q.months {
        Some(0) => 0, // All available history
        Some(m) => m.clamp(2, 120),
        None => 12,
    };
    let history = compute_net_worth_history(&state.pool, months).await?;
    Ok(Json(history))
}
