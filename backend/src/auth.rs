use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand_core::{OsRng, RngCore};
use axum::extract::{FromRef, FromRequestParts};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::db::models::User;
use crate::error::{AppError, AppResult};
use crate::AppState;

pub const SESSION_COOKIE_NAME: &str = "hb_session";
pub const SESSION_TTL_DAYS: i64 = 30;

pub fn hash_password(password: &str) -> AppResult<String> {
    if password.len() < 8 {
        return Err(AppError::BadRequest(
            "Password must be at least 8 characters long".to_string(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("Password hashing failed: {e}")))?
        .to_string();
    Ok(hash)
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn generate_random_token(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes))
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub async fn create_session(pool: &SqlitePool, user_id: &str) -> AppResult<String> {
    let raw_token = generate_random_token("hbs_");
    let token_hash = sha256_hex(&raw_token);
    let expires_at = (Utc::now() + Duration::days(SESSION_TTL_DAYS)).to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO sessions (token_hash, user_id, expires_at)
        VALUES (?1, ?2, ?3)
        "#,
    )
    .bind(&token_hash)
    .bind(user_id)
    .bind(&expires_at)
    .execute(pool)
    .await?;

    Ok(raw_token)
}

pub async fn delete_session(pool: &SqlitePool, raw_token: &str) -> AppResult<()> {
    let token_hash = sha256_hex(raw_token);
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?1")
        .bind(&token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

fn build_cookie(raw_token: String, max_age: time::Duration, secure: bool) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE_NAME, raw_token))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(secure)
        .max_age(max_age)
        .build()
}

pub fn build_session_cookie(raw_token: String, secure: bool) -> Cookie<'static> {
    build_cookie(raw_token, time::Duration::days(SESSION_TTL_DAYS), secure)
}

pub fn build_logout_cookie(secure: bool) -> Cookie<'static> {
    build_cookie(String::new(), time::Duration::seconds(0), secure)
}

pub async fn create_api_token(
    pool: &SqlitePool,
    user_id: &str,
    name: &str,
    scopes: &str,
) -> AppResult<(String, String, String)> {
    let id = Uuid::new_v4().to_string();
    let raw_token = generate_random_token("hbt_");
    let token_hash = sha256_hex(&raw_token);
    let prefix = raw_token.chars().take(12).collect::<String>();

    sqlx::query(
        r#"
        INSERT INTO api_tokens (id, user_id, name, token_hash, token_prefix, scopes)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        "#,
    )
    .bind(&id)
    .bind(user_id)
    .bind(name)
    .bind(&token_hash)
    .bind(&prefix)
    .bind(scopes)
    .execute(pool)
    .await?;

    Ok((id, prefix, raw_token))
}

pub(crate) async fn lookup_user_by_session(
    pool: &SqlitePool,
    raw_token: &str,
) -> AppResult<Option<User>> {
    let token_hash = sha256_hex(raw_token);
    let now = Utc::now().to_rfc3339();
    let user = sqlx::query_as::<_, User>(
        r#"
        SELECT u.id, u.username, u.password_hash, u.display_name, u.created_at
        FROM sessions s
        JOIN users u ON u.id = s.user_id
        WHERE s.token_hash = ?1 AND s.expires_at > ?2
        "#,
    )
    .bind(&token_hash)
    .bind(&now)
    .fetch_optional(pool)
    .await?;
    Ok(user)
}

async fn lookup_user_by_api_token(pool: &SqlitePool, raw_token: &str) -> AppResult<Option<User>> {
    let token_hash = sha256_hex(raw_token);
    let user = sqlx::query_as::<_, User>(
        r#"
        SELECT u.id, u.username, u.password_hash, u.display_name, u.created_at
        FROM api_tokens t
        JOIN users u ON u.id = t.user_id
        WHERE t.token_hash = ?1
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?;

    if user.is_some() {
        let _ = sqlx::query(
            "UPDATE api_tokens SET last_used_at = datetime('now') WHERE token_hash = ?1",
        )
        .bind(&token_hash)
        .execute(pool)
        .await;
    }

    Ok(user)
}

async fn extract_session_user<S>(
    parts: &mut Parts,
    state: &S,
    pool: &SqlitePool,
) -> Result<Option<User>, AppError>
where
    S: Send + Sync,
{
    let jar = CookieJar::from_request_parts(parts, state)
        .await
        .map_err(|_| AppError::Unauthorized("Missing session".to_string()))?;
    if let Some(cookie) = jar.get(SESSION_COOKIE_NAME) {
        return lookup_user_by_session(pool, cookie.value()).await;
    }
    Ok(None)
}

/// Authenticated user extractor (requires valid session cookie).
#[derive(Debug, Clone)]
pub struct AuthUser(pub User);

impl<S> FromRequestParts<S> for AuthUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        if let Some(user) = extract_session_user(parts, state, &app_state.pool).await? {
            return Ok(AuthUser(user));
        }

        Err(AppError::Unauthorized(
            "Authentication required".to_string(),
        ))
    }
}

/// Accepts EITHER a Bearer API token (e.g., Home Assistant) OR a valid session cookie.
#[derive(Debug, Clone)]
pub struct IntegrationAuth(pub User);

impl<S> FromRequestParts<S> for IntegrationAuth
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);

        if let Some(auth_header) = parts.headers.get(AUTHORIZATION)
            && let Ok(val) = auth_header.to_str()
            && let Some(token) = val.strip_prefix("Bearer ").map(str::trim)
            && let Some(user) = lookup_user_by_api_token(&app_state.pool, token).await?
        {
            return Ok(IntegrationAuth(user));
        }

        if let Some(user) = extract_session_user(parts, state, &app_state.pool).await? {
            return Ok(IntegrationAuth(user));
        }

        Err(AppError::Unauthorized(
            "Valid Bearer API token or session required".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_hex_matches_known_vector_and_is_deterministic() {
        let digest = sha256_hex("abc");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(digest, sha256_hex("abc"));
        assert_ne!(digest, sha256_hex("abcd"));
    }

    #[test]
    fn test_generate_random_token_has_prefix_entropy_and_uniqueness() {
        let s1 = generate_random_token("hbs_");
        let s2 = generate_random_token("hbs_");
        let api = generate_random_token("hbt_");

        assert!(s1.starts_with("hbs_"));
        assert!(api.starts_with("hbt_"));
        // 32 random bytes base64url (no pad) = 43 characters + 4-char prefix
        assert_eq!(s1.len(), 4 + 43);
        assert_eq!(api.len(), 4 + 43);
        assert_ne!(s1, s2);
    }

    #[test]
    fn test_cookie_builders_set_security_attributes() {
        let secure_session = build_session_cookie("hbs_token123".to_string(), true);
        assert_eq!(secure_session.name(), SESSION_COOKIE_NAME);
        assert_eq!(secure_session.value(), "hbs_token123");
        assert_eq!(secure_session.path(), Some("/"));
        assert_eq!(secure_session.http_only(), Some(true));
        assert_eq!(secure_session.same_site(), Some(SameSite::Lax));
        assert_eq!(secure_session.secure(), Some(true));
        assert_eq!(
            secure_session.max_age(),
            Some(time::Duration::days(SESSION_TTL_DAYS))
        );

        let insecure_session = build_session_cookie("hbs_token123".to_string(), false);
        assert_eq!(insecure_session.secure(), Some(false));

        let logout = build_logout_cookie(true);
        assert_eq!(logout.name(), SESSION_COOKIE_NAME);
        assert_eq!(logout.value(), "");
        assert_eq!(logout.path(), Some("/"));
        assert_eq!(logout.http_only(), Some(true));
        assert_eq!(logout.same_site(), Some(SameSite::Lax));
        assert_eq!(logout.secure(), Some(true));
        assert_eq!(logout.max_age(), Some(time::Duration::seconds(0)));
    }

    #[test]
    fn test_password_validation_and_malformed_hash_rejection() {
        for short in ["", "1234567", "short!"] {
            let err = hash_password(short).expect_err("short password must fail");
            assert!(
                matches!(err, AppError::BadRequest(_)),
                "expected BadRequest for '{short}', got {err:?}"
            );
        }

        // Malformed / non-PHC stored hashes must never panic or verify true
        assert!(!verify_password("supersecurepassword", ""));
        assert!(!verify_password("supersecurepassword", "plaintext-not-phc"));
        assert!(!verify_password(
            "supersecurepassword",
            "$argon2id$corrupted-hash"
        ));
    }
}
