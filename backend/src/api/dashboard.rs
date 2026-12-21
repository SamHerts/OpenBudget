use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::api::OverviewQuery;
use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::services::analytics::saved;
use crate::services::analytics::{
    compute_dashboard_overview, compute_net_worth_history, MonthlyDashboardOverview, NetWorthPoint,
};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/overview", get(monthly_overview))
        .route("/net-worth", get(net_worth_history))
        .route("/savings-target", get(get_savings_target).put(put_savings_target))
}

#[derive(serde::Serialize, Deserialize)]
struct SavingsTarget {
    /// Monthly Saved/Invested target in cents; `null` when none is set.
    monthly_target_cents: Option<i64>,
}

async fn get_savings_target(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<SavingsTarget>> {
    Ok(Json(SavingsTarget { monthly_target_cents: saved::monthly_target(&state.pool).await? }))
}

/// Sets the monthly Saved/Invested target; `null` or 0 clears it.
async fn put_savings_target(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<SavingsTarget>,
) -> AppResult<Json<SavingsTarget>> {
    let monthly_target_cents = saved::set_monthly_target(&state.pool, req.monthly_target_cents).await?;
    Ok(Json(SavingsTarget { monthly_target_cents }))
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
