use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::{Account, InvestmentHolding, InvestmentStatement};
use crate::error::{AppError, AppResult};
use crate::parsers::pdf::classify_holding_asset_class;
use crate::parsers::{StagedHolding, StagedInvestmentStatement};
use crate::services::investments::{
    compute_investments_overview, save_projection_settings, sync_investment_documents,
    upsert_investment_statement_tx, InvestmentsOverviewResponse, ProjectionSettingsPayload,
    SyncInvestmentDocsResult,
};
use crate::services::reconciliation::{self, ReturnsReport};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/overview", get(investments_overview))
        .route("/returns", get(investment_returns))
        .route("/sync-documents", post(sync_documents_handler))
        .route("/statements", post(upsert_statement))
        .route("/statements/{id}", delete(delete_statement))
        .route("/holdings", post(create_holding))
        .route("/holdings/{id}", patch(update_holding).delete(delete_holding))
        .route("/projection-settings", put(update_projection_settings))
}

async fn investments_overview(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<InvestmentsOverviewResponse>> {
    let overview = compute_investments_overview(&state.pool, Some(&state.config)).await?;
    Ok(Json(overview))
}

async fn sync_documents_handler(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<SyncInvestmentDocsResult>> {
    let res = sync_investment_documents(&state.pool, Some(&state.config)).await?;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct UpsertStatementRequest {
    account_id: String,
    statement_date: String,
    period_start: Option<String>,
    #[serde(default)]
    beginning_balance_cents: i64,
    ending_balance_cents: i64,
    #[serde(default)]
    cash_balance_cents: i64,
    #[serde(default)]
    securities_value_cents: i64,
    #[serde(default)]
    employee_contributions_cents: i64,
    #[serde(default)]
    employer_contributions_cents: i64,
    #[serde(default)]
    ytd_employee_contributions_cents: i64,
    #[serde(default)]
    ytd_employer_contributions_cents: i64,
    #[serde(default)]
    dividends_cents: i64,
    #[serde(default)]
    ytd_dividends_cents: i64,
    #[serde(default)]
    fees_cents: i64,
    #[serde(default)]
    net_transfers_cents: i64,
    #[serde(default)]
    gain_loss_cents: i64,
    #[serde(default)]
    ytd_gain_loss_cents: i64,
    vested_balance_cents: Option<i64>,
    prior_year_end_value_cents: Option<i64>,
    #[serde(default)]
    estimated_annual_income_cents: i64,
    #[serde(default)]
    holdings: Vec<StagedHolding>,
    #[serde(default)]
    notes: String,
    #[serde(default = "default_true")]
    update_balance_snapshot: bool,
}

fn default_true() -> bool {
    true
}

async fn upsert_statement(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<UpsertStatementRequest>,
) -> AppResult<Json<InvestmentStatement>> {
    if req.account_id.trim().is_empty() || req.statement_date.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Account and statement date are required".to_string(),
        ));
    }

    let acct = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(&req.account_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Account not found".to_string()))?;

    let securities_value = if req.securities_value_cents != 0 {
        req.securities_value_cents
    } else {
        req.ending_balance_cents - req.cash_balance_cents
    };
    let net_transfers = if req.net_transfers_cents != 0 {
        req.net_transfers_cents
    } else {
        req.employee_contributions_cents + req.employer_contributions_cents
    };
    let gain_loss = if req.gain_loss_cents != 0 || req.beginning_balance_cents == 0 {
        req.gain_loss_cents
    } else {
        req.ending_balance_cents - req.beginning_balance_cents - net_transfers
    };

    let staged = StagedInvestmentStatement {
        statement_date: req.statement_date.trim().to_string(),
        period_start: req.period_start.filter(|s| !s.trim().is_empty()),
        beginning_balance_cents: req.beginning_balance_cents,
        ending_balance_cents: req.ending_balance_cents,
        cash_balance_cents: req.cash_balance_cents,
        securities_value_cents: securities_value,
        employee_contributions_cents: req.employee_contributions_cents,
        employer_contributions_cents: req.employer_contributions_cents,
        ytd_employee_contributions_cents: req.ytd_employee_contributions_cents,
        ytd_employer_contributions_cents: req.ytd_employer_contributions_cents,
        dividends_cents: req.dividends_cents,
        ytd_dividends_cents: req.ytd_dividends_cents,
        fees_cents: req.fees_cents.abs(),
        net_transfers_cents: net_transfers,
        gain_loss_cents: gain_loss,
        ytd_gain_loss_cents: req.ytd_gain_loss_cents,
        vested_balance_cents: req.vested_balance_cents,
        prior_year_end_value_cents: req.prior_year_end_value_cents,
        estimated_annual_income_cents: req.estimated_annual_income_cents,
        holdings: req.holdings,
    };

    let mut tx_db = state.pool.begin().await?;
    let (stmt_id, _) =
        upsert_investment_statement_tx(&mut tx_db, &acct.id, None, &staged, req.notes.trim())
            .await?;

    if req.update_balance_snapshot {
        sqlx::query(
            r#"
            INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
            VALUES (?1, ?2, ?3, ?4, 'manual', 'Investment statement')
            ON CONFLICT(account_id, snapshot_date) DO UPDATE SET
                balance_cents = excluded.balance_cents
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&acct.id)
        .bind(&staged.statement_date)
        .bind(staged.ending_balance_cents)
        .execute(&mut *tx_db)
        .await?;

        if acct
            .balance_updated_at
            .as_deref()
            .is_none_or(|existing| staged.statement_date.as_str() >= existing)
        {
            sqlx::query(
                "UPDATE accounts SET current_balance_cents = ?1, balance_updated_at = ?2, updated_at = datetime('now') WHERE id = ?3",
            )
            .bind(staged.ending_balance_cents)
            .bind(&staged.statement_date)
            .bind(&acct.id)
            .execute(&mut *tx_db)
            .await?;
        }
    }

    tx_db.commit().await?;

    let row = sqlx::query_as::<_, InvestmentStatement>(
        "SELECT * FROM investment_statements WHERE id = ?1",
    )
    .bind(&stmt_id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(row))
}

async fn delete_statement(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM investment_statements WHERE id = ?1",
        &id,
        "Investment statement not found",
    )
    .await
}

#[derive(Deserialize)]
struct CreateHoldingRequest {
    account_id: String,
    as_of_date: String,
    symbol: String,
    #[serde(default)]
    name: String,
    asset_class: Option<String>,
    #[serde(default)]
    quantity: f64,
    #[serde(default)]
    price_cents: i64,
    market_value_cents: i64,
    cost_basis_cents: Option<i64>,
    unrealized_gain_cents: Option<i64>,
    est_annual_income_cents: Option<i64>,
    yield_bps: Option<i64>,
    #[serde(default)]
    notes: String,
}

fn validate_asset_class<'a>(raw: Option<&'a str>, symbol: &str, name: &str) -> &'a str {
    if let Some(ac) = raw
        && matches!(
            ac,
            "us_equity"
                | "intl_equity"
                | "fixed_income"
                | "real_estate"
                | "commodities"
                | "cash"
                | "other"
        )
    {
        return ac;
    }
    classify_holding_asset_class(symbol, name, None)
}

async fn create_holding(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateHoldingRequest>,
) -> AppResult<Json<InvestmentHolding>> {
    let sym = req.symbol.trim().to_uppercase();
    if sym.is_empty() || req.account_id.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Account and ticker symbol are required".to_string(),
        ));
    }

    let name = if req.name.trim().is_empty() {
        sym.clone()
    } else {
        req.name.trim().to_string()
    };
    let asset_class = validate_asset_class(req.asset_class.as_deref(), &sym, &name);
    let price_cents = if req.price_cents > 0 {
        req.price_cents
    } else if req.quantity > 0.00001 {
        (req.market_value_cents as f64 / req.quantity).round() as i64
    } else {
        0
    };
    let unrealized_gain_cents = req.unrealized_gain_cents.or_else(|| {
        req.cost_basis_cents
            .map(|cb| req.market_value_cents - cb)
    });
    let yield_bps = req.yield_bps.or_else(|| {
        req.est_annual_income_cents.and_then(|inc| {
            if req.market_value_cents > 0 {
                Some(((inc as f64 / req.market_value_cents as f64) * 10_000.0).round() as i64)
            } else {
                None
            }
        })
    });

    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO investment_holdings (
            id, account_id, statement_id, as_of_date, symbol, name, asset_class,
            quantity, price_cents, market_value_cents, cost_basis_cents,
            unrealized_gain_cents, est_annual_income_cents, yield_bps, notes
        )
        VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        "#,
    )
    .bind(&id)
    .bind(req.account_id.trim())
    .bind(req.as_of_date.trim())
    .bind(&sym)
    .bind(&name)
    .bind(asset_class)
    .bind(req.quantity)
    .bind(price_cents)
    .bind(req.market_value_cents)
    .bind(req.cost_basis_cents)
    .bind(unrealized_gain_cents)
    .bind(req.est_annual_income_cents)
    .bind(yield_bps)
    .bind(req.notes.trim())
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, InvestmentHolding>(
        "SELECT * FROM investment_holdings WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(row))
}

#[derive(Deserialize)]
struct UpdateHoldingRequest {
    symbol: Option<String>,
    name: Option<String>,
    asset_class: Option<String>,
    quantity: Option<f64>,
    price_cents: Option<i64>,
    market_value_cents: Option<i64>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    cost_basis_cents: Option<Option<i64>>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    est_annual_income_cents: Option<Option<i64>>,
    notes: Option<String>,
}

async fn update_holding(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateHoldingRequest>,
) -> AppResult<Json<InvestmentHolding>> {
    let existing = sqlx::query_as::<_, InvestmentHolding>(
        "SELECT * FROM investment_holdings WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Holding not found".to_string()))?;

    let symbol = req
        .symbol
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.symbol);
    let name = req
        .name
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.name);
    let asset_class = req
        .asset_class
        .as_deref()
        .map(|ac| validate_asset_class(Some(ac), &symbol, &name).to_string())
        .unwrap_or(existing.asset_class);
    let quantity = req.quantity.unwrap_or(existing.quantity);
    let market_value_cents = req.market_value_cents.unwrap_or(existing.market_value_cents);
    let price_cents = req.price_cents.unwrap_or(existing.price_cents);
    let cost_basis_cents = req.cost_basis_cents.unwrap_or(existing.cost_basis_cents);
    let unrealized_gain_cents = cost_basis_cents.map(|cb| market_value_cents - cb);
    let est_annual_income_cents = req
        .est_annual_income_cents
        .unwrap_or(existing.est_annual_income_cents);
    let yield_bps = est_annual_income_cents.and_then(|inc| {
        if market_value_cents > 0 {
            Some(((inc as f64 / market_value_cents as f64) * 10_000.0).round() as i64)
        } else {
            None
        }
    });
    let notes = req.notes.unwrap_or(existing.notes);

    sqlx::query(
        r#"
        UPDATE investment_holdings
        SET symbol = ?1, name = ?2, asset_class = ?3, quantity = ?4,
            price_cents = ?5, market_value_cents = ?6, cost_basis_cents = ?7,
            unrealized_gain_cents = ?8, est_annual_income_cents = ?9,
            yield_bps = ?10, notes = ?11
        WHERE id = ?12
        "#,
    )
    .bind(&symbol)
    .bind(&name)
    .bind(&asset_class)
    .bind(quantity)
    .bind(price_cents)
    .bind(market_value_cents)
    .bind(cost_basis_cents)
    .bind(unrealized_gain_cents)
    .bind(est_annual_income_cents)
    .bind(yield_bps)
    .bind(&notes)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let updated = sqlx::query_as::<_, InvestmentHolding>(
        "SELECT * FROM investment_holdings WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(updated))
}

async fn delete_holding(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM investment_holdings WHERE id = ?1",
        &id,
        "Holding not found",
    )
    .await
}

async fn update_projection_settings(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<ProjectionSettingsPayload>,
) -> AppResult<Json<ProjectionSettingsPayload>> {
    let saved = save_projection_settings(&state.pool, &req).await?;
    Ok(Json(saved))
}

#[derive(Deserialize)]
struct ReturnsQuery {
    range: Option<String>,
}

/// Growth and return per investment account over `range` (ytd, 12m, all), net of transfers.
async fn investment_returns(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<ReturnsQuery>,
) -> AppResult<Json<ReturnsReport>> {
    let range = q.range.as_deref().unwrap_or("ytd");
    Ok(Json(reconciliation::investment_returns(&state.pool, range).await?))
}
