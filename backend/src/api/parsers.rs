use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::ParserProfile;
use crate::error::{AppError, AppResult};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_profiles).post(create_profile))
        .route("/{id}", delete(delete_profile))
}

async fn list_profiles(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<Vec<ParserProfile>>> {
    let rows = sqlx::query_as::<_, ParserProfile>(
        "SELECT * FROM parser_profiles ORDER BY format ASC, name ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct CreateProfileRequest {
    name: String,
    format: String, // csv, pdf_statement, pdf_paystub, pdf_bill
    #[serde(default)]
    institution: String,
    default_account_id: Option<String>,
    config_json: serde_json::Value,
}

async fn create_profile(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateProfileRequest>,
) -> AppResult<Json<ParserProfile>> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Profile name is required".to_string()));
    }
    let id = Uuid::new_v4().to_string();
    let cfg_str = serde_json::to_string(&req.config_json)
        .map_err(|e| AppError::BadRequest(format!("Invalid JSON config: {e}")))?;

    sqlx::query(
        r#"
        INSERT INTO parser_profiles (id, name, format, institution, default_account_id, config_json, is_builtin)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
        "#,
    )
    .bind(&id)
    .bind(name)
    .bind(&req.format)
    .bind(req.institution.trim())
    .bind(&req.default_account_id)
    .bind(&cfg_str)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, ParserProfile>("SELECT * FROM parser_profiles WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

async fn delete_profile(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM parser_profiles WHERE id = ?1",
        &id,
        "Parser profile not found",
    )
    .await
}
