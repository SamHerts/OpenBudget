pub mod accounts;
pub mod ai;
pub mod auth;
pub mod bills;
pub mod budgets;
pub mod categories;
pub mod dashboard;
pub mod inbox;
pub mod integrations;
pub mod investments;
pub mod mortgages;
pub mod parsers;
pub mod paystubs;
pub mod rules;
pub mod taxes;
pub mod transactions;
pub mod transfers;

use axum::extract::DefaultBodyLimit;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Deserializer};
use sqlx::SqlitePool;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::error::{AppError, AppResult};
use crate::services::analytics::{default_current_month, OverviewRequest, OverviewTimeframe};
use crate::AppState;

/// Deserializes a JSON field into `Option<Option<T>>` so PATCH handlers can distinguish
/// between a field being omitted (`None`) versus explicitly set to `null` (`Some(None)`).
pub(crate) fn deserialize_double_option<'de, T, D>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

/// Shared query parameters for multi-timeframe dashboard & AI insights endpoints.
#[derive(Deserialize)]
pub(crate) struct OverviewQuery {
    pub month: Option<String>,
    pub timeframe: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
}

impl OverviewQuery {
    pub(crate) fn into_request(self) -> AppResult<OverviewRequest> {
        let timeframe = OverviewTimeframe::parse(self.timeframe.as_deref())?;
        let anchor_month = self
            .month
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(default_current_month);
        Ok(OverviewRequest {
            timeframe,
            anchor_month,
            start_date: self.start,
            end_date: self.end,
        })
    }
}

/// Executes a single-id `DELETE` query and returns `404 Not Found` if no row matched.
pub(crate) async fn delete_row_or_not_found(
    pool: &SqlitePool,
    sql: &'static str,
    id: &str,
    not_found_msg: &str,
) -> AppResult<Json<serde_json::Value>> {
    let result = sqlx::query(sql).bind(id).execute(pool).await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(not_found_msg.to_string()));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn health_check() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "homebudget",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

pub fn build_router(state: AppState) -> Router {
    let api_v1 = Router::new()
        .route("/health", get(health_check))
        .nest("/auth", auth::router())
        .nest("/accounts", accounts::router())
        .nest("/budgets", budgets::router())
        .nest("/categories", categories::router())
        .nest("/transactions", transactions::router())
        .nest("/transfers", transfers::router())
        .nest("/inbox", inbox::router())
        .nest("/parsers", parsers::router())
        .nest("/paystubs", paystubs::router())
        .nest("/bills", bills::router())
        .nest("/mortgages", mortgages::router())
        .nest("/investments", investments::router())
        .nest("/taxes", taxes::router())
        .nest("/rules", rules::router())
        .nest("/dashboard", dashboard::router())
        .nest("/ai", ai::router())
        .nest("/integrations", integrations::router());

    let mut router = Router::new()
        .nest("/api/v1", api_v1)
        // Allow batch PDF/CSV statement uploads up to 50 MB
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());

    // Serve compiled SPA frontend if present (used in single-container Synology Docker deploy)
    let frontend_dir = state.config.frontend_dir.clone();
    let index_html = frontend_dir.join("index.html");
    if index_html.exists() {
        let serve_dir = ServeDir::new(&frontend_dir).not_found_service(ServeFile::new(index_html));
        router = router.fallback_service(serve_dir);
    }

    router
}
