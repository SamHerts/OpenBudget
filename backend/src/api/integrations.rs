use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::{AuthUser, IntegrationAuth};
use crate::error::AppResult;
use crate::providers::list_providers;
use crate::services::analytics::{compute_monthly_overview, default_current_month};
use crate::services::demo::{clear_financial_data, load_demo_data};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/home-assistant/summary", get(home_assistant_summary))
        .route("/providers", get(get_providers))
        .route("/system", get(system_info))
        .route("/demo/load", post(load_demo))
        .route("/demo/clear", post(clear_demo))
}

#[derive(Serialize)]
struct HomeAssistantSummary {
    month: String,
    net_worth_dollars: f64,
    total_assets_dollars: f64,
    total_liabilities_dollars: f64,
    liquid_cash_dollars: f64,
    investments_and_retirement_dollars: f64,
    mtd_income_dollars: f64,
    mtd_spending_dollars: f64,
    mtd_net_savings_dollars: f64,
    savings_rate_pct: f64,
    pending_inbox_documents: i64,
    upcoming_bills_count: usize,
    overdue_bills_count: usize,
    bill_anomalies_count: usize,
}

async fn home_assistant_summary(
    State(state): State<AppState>,
    IntegrationAuth(_): IntegrationAuth,
) -> AppResult<Json<HomeAssistantSummary>> {
    let month = default_current_month();
    let ov = compute_monthly_overview(&state.pool, &month).await?;

    let upcoming = ov.bills.iter().filter(|b| b.status == "upcoming").count();
    let overdue = ov.bills.iter().filter(|b| b.status == "overdue").count();
    let anomalies = ov.bills.iter().filter(|b| b.is_anomaly).count();

    let round2 = |cents: i64| cents as f64 / 100.0;

    Ok(Json(HomeAssistantSummary {
        month: ov.month,
        net_worth_dollars: round2(ov.net_worth.net_worth_cents),
        total_assets_dollars: round2(ov.net_worth.total_assets_cents),
        total_liabilities_dollars: round2(ov.net_worth.total_liabilities_cents),
        liquid_cash_dollars: round2(ov.net_worth.cash_cents),
        investments_and_retirement_dollars: round2(
            ov.net_worth.investments_cents + ov.net_worth.retirement_cents,
        ),
        mtd_income_dollars: round2(ov.income_cents),
        mtd_spending_dollars: round2(ov.spending_cents),
        mtd_net_savings_dollars: round2(ov.net_savings_cents),
        savings_rate_pct: (ov.savings_rate_pct * 10.0).round() / 10.0,
        pending_inbox_documents: ov.pending_inbox_count,
        upcoming_bills_count: upcoming,
        overdue_bills_count: overdue,
        bill_anomalies_count: anomalies,
    }))
}

async fn get_providers(AuthUser(_): AuthUser) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "providers": list_providers() }))
}

async fn system_info(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    let pdftotext_available = tokio::process::Command::new("pdftotext")
        .arg("-v")
        .output()
        .await
        .is_ok();
    let (doc_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM documents")
        .fetch_one(&state.pool)
        .await?;
    let (tx_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM transactions")
        .fetch_one(&state.pool)
        .await?;

    Ok(Json(serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "data_dir": state.config.data_dir.display().to_string(),
        "inbox_dir": state.config.inbox_dir().display().to_string(),
        "archive_dir": state.config.archive_dir().display().to_string(),
        "db_path": state.config.db_path().display().to_string(),
        "watch_interval_secs": state.config.watch_interval_secs,
        "pdftotext_available": pdftotext_available,
        "document_count": doc_count,
        "transaction_count": tx_count,
    })))
}

async fn load_demo(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    load_demo_data(&state.pool).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn clear_demo(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    clear_financial_data(&state.pool).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
