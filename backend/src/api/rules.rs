use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::{CategorizationRule, Category};
use crate::error::{AppError, AppResult};
use crate::rules::{
    classify_purchase_description, load_compiled_rules, run_rules_retroactively,
    train_memory_with_notes, ClassificationResult,
};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_rules).post(create_rule))
        .route("/apply", post(apply_rules))
        .route("/classify", post(classify_purchase))
        .route("/{id}", patch(update_rule).delete(delete_rule))
}

async fn list_rules(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<Vec<CategorizationRule>>> {
    let rows = sqlx::query_as::<_, CategorizationRule>(
        "SELECT * FROM categorization_rules ORDER BY priority ASC, created_at ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct CreateRuleRequest {
    name: String,
    #[serde(default = "default_priority")]
    priority: i64,
    #[serde(default = "default_field")]
    match_field: String,
    #[serde(default = "default_type")]
    match_type: String,
    match_pattern: String,
    account_id: Option<String>,
    min_amount_cents: Option<i64>,
    max_amount_cents: Option<i64>,
    set_category_id: Option<String>,
    set_merchant: Option<String>,
    set_is_transfer: Option<bool>,
}

fn default_priority() -> i64 {
    100
}
fn default_field() -> String {
    "any".to_string()
}
fn default_type() -> String {
    "contains".to_string()
}

async fn create_rule(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateRuleRequest>,
) -> AppResult<Json<CategorizationRule>> {
    if req.match_pattern.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Match pattern cannot be empty".to_string(),
        ));
    }
    if req.match_type == "regex" && regex::Regex::new(&req.match_pattern).is_err() {
        return Err(AppError::BadRequest(
            "Invalid regular expression syntax".to_string(),
        ));
    }

    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO categorization_rules (
            id, name, priority, match_field, match_type, match_pattern,
            account_id, min_amount_cents, max_amount_cents,
            set_category_id, set_merchant, set_is_transfer, is_active
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1)
        "#,
    )
    .bind(&id)
    .bind(req.name.trim())
    .bind(req.priority)
    .bind(&req.match_field)
    .bind(&req.match_type)
    .bind(req.match_pattern.trim())
    .bind(&req.account_id)
    .bind(req.min_amount_cents)
    .bind(req.max_amount_cents)
    .bind(&req.set_category_id)
    .bind(req.set_merchant.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(req.set_is_transfer.map(|b| if b { 1 } else { 0 }))
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, CategorizationRule>(
        "SELECT * FROM categorization_rules WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct UpdateRuleRequest {
    name: Option<String>,
    priority: Option<i64>,
    match_field: Option<String>,
    match_type: Option<String>,
    match_pattern: Option<String>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    account_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    set_category_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    set_merchant: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    set_is_transfer: Option<Option<bool>>,
    is_active: Option<bool>,
}

async fn update_rule(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateRuleRequest>,
) -> AppResult<Json<CategorizationRule>> {
    let existing = sqlx::query_as::<_, CategorizationRule>(
        "SELECT * FROM categorization_rules WHERE id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Rule not found".to_string()))?;

    let name = req
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.name);
    let match_field = req.match_field.unwrap_or(existing.match_field);
    if !matches!(match_field.as_str(), "any" | "merchant" | "description") {
        return Err(AppError::BadRequest(format!(
            "Invalid match_field '{match_field}'. Expected one of: any, merchant, description"
        )));
    }
    let match_type = req.match_type.unwrap_or(existing.match_type);
    if !matches!(
        match_type.as_str(),
        "contains" | "starts_with" | "exact" | "regex"
    ) {
        return Err(AppError::BadRequest(format!(
            "Invalid match_type '{match_type}'. Expected one of: contains, starts_with, exact, regex"
        )));
    }
    let pattern = req
        .match_pattern
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.match_pattern);
    if pattern.is_empty() {
        return Err(AppError::BadRequest(
            "Match pattern cannot be empty".to_string(),
        ));
    }
    if match_type == "regex" && regex::Regex::new(&pattern).is_err() {
        return Err(AppError::BadRequest(
            "Invalid regular expression syntax".to_string(),
        ));
    }

    let account_id = match req.account_id {
        Some(v) => v.filter(|s| !s.trim().is_empty()),
        None => existing.account_id,
    };
    let set_cat = match req.set_category_id {
        Some(v) => v.filter(|s| !s.trim().is_empty()),
        None => existing.set_category_id,
    };
    let set_merc = match req.set_merchant {
        Some(v) => v
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        None => existing.set_merchant,
    };
    let set_tr = match req.set_is_transfer {
        Some(v) => v.map(|b| if b { 1 } else { 0 }),
        None => existing.set_is_transfer,
    };

    sqlx::query(
        r#"
        UPDATE categorization_rules
        SET name = ?1, priority = ?2, match_field = ?3, match_type = ?4, match_pattern = ?5,
            account_id = ?6, set_category_id = ?7, set_merchant = ?8, set_is_transfer = ?9,
            is_active = ?10
        WHERE id = ?11
        "#,
    )
    .bind(&name)
    .bind(req.priority.unwrap_or(existing.priority))
    .bind(&match_field)
    .bind(&match_type)
    .bind(&pattern)
    .bind(&account_id)
    .bind(&set_cat)
    .bind(&set_merc)
    .bind(set_tr)
    .bind(
        req.is_active
            .map(|b| if b { 1 } else { 0 })
            .unwrap_or(existing.is_active),
    )
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, CategorizationRule>(
        "SELECT * FROM categorization_rules WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

async fn delete_rule(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM categorization_rules WHERE id = ?1",
        &id,
        "Rule not found",
    )
    .await
}

#[derive(Deserialize)]
struct ApplyRulesRequest {
    #[serde(default)]
    only_uncategorized: bool,
}

async fn apply_rules(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<ApplyRulesRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let updated = run_rules_retroactively(&state.pool, req.only_uncategorized).await?;
    Ok(Json(serde_json::json!({ "updated": updated })))
}

#[derive(Deserialize)]
struct ClassifyPurchaseRequest {
    description: String,
    #[serde(default)]
    merchant: String,
    amount_cents: Option<i64>,
}

async fn classify_purchase(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<ClassifyPurchaseRequest>,
) -> AppResult<Json<ClassificationResult>> {
    let categories =
        sqlx::query_as::<_, Category>("SELECT * FROM categories ORDER BY sort_order ASC")
            .fetch_all(&state.pool)
            .await?;
    let rules = load_compiled_rules(&state.pool).await?;
    let memory = train_memory_with_notes(&state.pool).await?;

    let result = classify_purchase_description(
        &req.description,
        &req.merchant,
        req.amount_cents,
        &categories,
        &rules,
        &memory,
    );
    Ok(Json(result))
}
