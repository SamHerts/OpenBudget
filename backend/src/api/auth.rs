use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use axum_extra::extract::cookie::CookieJar;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::{
    build_logout_cookie, build_session_cookie, create_api_token, create_session, delete_session,
    hash_password, lookup_user_by_session, verify_password, AuthUser, SESSION_COOKIE_NAME,
};
use crate::db::models::{ApiTokenRow, User};
use crate::error::{AppError, AppResult};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/status", get(auth_status))
        .route("/setup", post(setup_initial_user))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/password", post(change_password))
        .route("/tokens", get(list_tokens).post(create_token))
        .route("/tokens/{id}", delete(revoke_token))
}

#[derive(Serialize)]
struct AuthStatusResponse {
    needs_setup: bool,
    authenticated: bool,
    user: Option<User>,
}

async fn auth_status(
    State(state): State<AppState>,
    jar: CookieJar,
) -> AppResult<Json<AuthStatusResponse>> {
    let (user_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(&state.pool)
        .await?;

    if user_count == 0 {
        return Ok(Json(AuthStatusResponse {
            needs_setup: true,
            authenticated: false,
            user: None,
        }));
    }

    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME)
        && let Some(u) = lookup_user_by_session(&state.pool, cookie.value()).await?
    {
        return Ok(Json(AuthStatusResponse {
            needs_setup: false,
            authenticated: true,
            user: Some(u),
        }));
    }

    Ok(Json(AuthStatusResponse {
        needs_setup: false,
        authenticated: false,
        user: None,
    }))
}

#[derive(Deserialize)]
struct SetupRequest {
    username: String,
    password: String,
    display_name: Option<String>,
}

async fn setup_initial_user(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(req): Json<SetupRequest>,
) -> AppResult<(CookieJar, Json<User>)> {
    let (user_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(&state.pool)
        .await?;
    if user_count > 0 {
        return Err(AppError::Conflict(
            "Initial setup already completed".to_string(),
        ));
    }

    let username = req.username.trim().to_lowercase();
    if username.len() < 3 {
        return Err(AppError::BadRequest(
            "Username must be at least 3 characters".to_string(),
        ));
    }
    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_string();

    let password_hash = hash_password(&req.password)?;
    let user_id = Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, display_name) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(&user_id)
    .bind(&username)
    .bind(&password_hash)
    .bind(&display_name)
    .execute(&state.pool)
    .await?;

    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?1")
        .bind(&user_id)
        .fetch_one(&state.pool)
        .await?;

    let token = create_session(&state.pool, &user.id).await?;
    let cookie = build_session_cookie(token, state.config.cookie_secure);

    Ok((jar.add(cookie), Json(user)))
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> AppResult<(CookieJar, Json<User>)> {
    let username = req.username.trim().to_lowercase();
    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE username = ?1")
        .bind(&username)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Invalid username or password".to_string()))?;

    if !verify_password(&req.password, &user.password_hash) {
        return Err(AppError::Unauthorized(
            "Invalid username or password".to_string(),
        ));
    }

    let token = create_session(&state.pool, &user.id).await?;
    let cookie = build_session_cookie(token, state.config.cookie_secure);

    Ok((jar.add(cookie), Json(user)))
}

async fn logout(State(state): State<AppState>, jar: CookieJar) -> AppResult<(CookieJar, Json<serde_json::Value>)> {
    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME) {
        let _ = delete_session(&state.pool, cookie.value()).await;
    }
    let clear = build_logout_cookie(state.config.cookie_secure);
    Ok((jar.add(clear), Json(serde_json::json!({ "ok": true }))))
}

async fn me(AuthUser(user): AuthUser) -> Json<User> {
    Json(user)
}

#[derive(Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<ChangePasswordRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if !verify_password(&req.current_password, &user.password_hash) {
        return Err(AppError::BadRequest(
            "Current password is incorrect".to_string(),
        ));
    }
    let new_hash = hash_password(&req.new_password)?;
    sqlx::query("UPDATE users SET password_hash = ?1 WHERE id = ?2")
        .bind(&new_hash)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn list_tokens(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> AppResult<Json<Vec<ApiTokenRow>>> {
    let rows = sqlx::query_as::<_, ApiTokenRow>(
        "SELECT * FROM api_tokens WHERE user_id = ?1 ORDER BY created_at DESC",
    )
    .bind(&user.id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct CreateTokenRequest {
    name: String,
    scopes: Option<String>,
}

#[derive(Serialize)]
struct CreateTokenResponse {
    id: String,
    name: String,
    token_prefix: String,
    raw_token: String,
    scopes: String,
}

async fn create_token(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<CreateTokenRequest>,
) -> AppResult<Json<CreateTokenResponse>> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Token name is required".to_string()));
    }
    let scopes = req
        .scopes
        .unwrap_or_else(|| "home_assistant:read".to_string());
    let (id, prefix, raw) = create_api_token(&state.pool, &user.id, name, &scopes).await?;
    Ok(Json(CreateTokenResponse {
        id,
        name: name.to_string(),
        token_prefix: prefix,
        raw_token: raw,
        scopes,
    }))
}

async fn revoke_token(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let res = sqlx::query("DELETE FROM api_tokens WHERE id = ?1 AND user_id = ?2")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("API token not found".to_string()));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}
