//! Integration tests for authentication, authorization, session lifecycle,
//! password changes, expired session rejection, and Bearer API token security.
//!
//! Tests that exercise password hashing or verification use [`setup_app`] and
//! hit the real Argon2 endpoints (`/auth/setup`, `/auth/login`, `/auth/password`).
//! Tests that only inspect route protection, expired sessions, or API tokens use
//! [`setup_authenticated_app`] to avoid unnecessary debug-mode Argon2 overhead.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use chrono::{Duration, Utc};
use serde_json::json;

use homebudget::auth::{create_api_token, sha256_hex, SESSION_COOKIE_NAME};

use crate::common::{read_json, setup_app, setup_authenticated_app};

#[tokio::test]
async fn test_unauthenticated_requests_rejected_across_protected_routes() {
    let mut app = setup_authenticated_app().await;
    // Drop the session cookie so requests are completely unauthenticated.
    app.cookie = None;

    // Public endpoints must remain accessible without authentication.
    let (status, health) = app.get_json("/api/v1/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    let (status, auth_status) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(auth_status["needs_setup"], false);
    assert_eq!(auth_status["authenticated"], false);
    assert!(auth_status["user"].is_null());

    // Protected routes spanning every domain (including settings, AI, inbox, and integrations).
    let protected_routes: &[(Method, &str, bool)] = &[
        // Auth & token management (Settings -> Security / Home Assistant)
        (Method::GET, "/api/v1/auth/me", false),
        (Method::POST, "/api/v1/auth/password", true),
        (Method::GET, "/api/v1/auth/tokens", false),
        (Method::POST, "/api/v1/auth/tokens", true),
        (Method::DELETE, "/api/v1/auth/tokens/tok-nonexistent", false),
        // Accounts & check-in
        (Method::GET, "/api/v1/accounts", false),
        (Method::POST, "/api/v1/accounts", true),
        (Method::POST, "/api/v1/accounts/check-in", true),
        // Categories & transactions
        (Method::GET, "/api/v1/categories", false),
        (Method::GET, "/api/v1/transactions", false),
        (Method::GET, "/api/v1/transactions/summary", false),
        (Method::POST, "/api/v1/transactions/bulk", true),
        // Recurring bills
        (Method::GET, "/api/v1/bills", false),
        (Method::POST, "/api/v1/bills", true),
        // Inbox, vault & parsers
        (Method::GET, "/api/v1/inbox", false),
        (Method::GET, "/api/v1/inbox/vault", false),
        (Method::POST, "/api/v1/inbox/scan-folder", false),
        (Method::GET, "/api/v1/parsers", false),
        // Personal finance verticals & dashboard
        (Method::GET, "/api/v1/paystubs", false),
        (Method::GET, "/api/v1/mortgages", false),
        (Method::GET, "/api/v1/investments/overview", false),
        (Method::PUT, "/api/v1/investments/projection-settings", true),
        (Method::GET, "/api/v1/taxes/overview", false),
        (Method::GET, "/api/v1/rules", false),
        (Method::GET, "/api/v1/dashboard/overview", false),
        // AI assistant & AI settings
        (Method::GET, "/api/v1/ai/status", false),
        (Method::POST, "/api/v1/ai/config", true),
        (Method::POST, "/api/v1/ai/chat", true),
        // System settings & integrations
        (Method::GET, "/api/v1/integrations/system", false),
        (Method::GET, "/api/v1/integrations/providers", false),
        (Method::GET, "/api/v1/integrations/home-assistant/summary", false),
        (Method::POST, "/api/v1/integrations/demo/load", false),
    ];

    // 1. Missing session cookie / Authorization header
    for (method, path, send_json) in protected_routes {
        let body = send_json.then(|| json!({}));
        let resp = app.request(method.clone(), path, body).await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "expected 401 without credentials for {method} {path}"
        );
    }

    // 2. Forged / unknown session cookie must also be rejected everywhere
    app.cookie = Some(format!(
        "{SESSION_COOKIE_NAME}=hbs_forged_session_token_that_does_not_exist"
    ));
    for (method, path, send_json) in protected_routes {
        let body = send_json.then(|| json!({}));
        let resp = app.request(method.clone(), path, body).await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "expected 401 with forged cookie for {method} {path}"
        );
    }
}

#[tokio::test]
async fn test_auth_setup_validation_and_duplicate_lockout() {
    let mut app = setup_app().await;

    // 1. Fresh DB requires initial setup
    let (status, auth_status) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(auth_status["needs_setup"], true);
    assert_eq!(auth_status["authenticated"], false);
    assert!(auth_status["user"].is_null());

    // 2. Short username (< 3 chars after trim) -> 400 Bad Request
    let (status, err) = app
        .post_json(
            "/api/v1/auth/setup",
            json!({
                "username": " ab ",
                "password": "validpassword123"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().unwrap().contains("3 characters"));

    // 3. Short password (< 8 chars) -> 400 Bad Request and leaves setup unlocked
    let (status, err) = app
        .post_json(
            "/api/v1/auth/setup",
            json!({
                "username": "alice",
                "password": "short7!"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().unwrap().contains("8 characters"));

    let (_, still_needs) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(still_needs["needs_setup"], true);

    // 4. Valid initial setup normalizes username, defaults blank display_name, sets cookie
    let resp = app
        .post_raw(
            "/api/v1/auth/setup",
            json!({
                "username": "  Alice  ",
                "password": "supersecurepassword",
                "display_name": "   "
            }),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("Set-Cookie header on setup")
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.starts_with(&format!("{SESSION_COOKIE_NAME}=hbs_")));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/"));

    app.set_cookie_from_response(&resp);
    let user = read_json(resp).await;
    assert_eq!(user["username"], "alice");
    assert_eq!(user["display_name"], "alice");
    assert!(
        user.get("password_hash").is_none(),
        "password_hash must never be serialized in API responses"
    );

    // Stored hash in SQLite must be an Argon2 PHC string, never plaintext
    let (stored_hash,): (String,) =
        sqlx::query_as("SELECT password_hash FROM users WHERE username = 'alice'")
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert!(stored_hash.starts_with("$argon2"));
    assert_ne!(stored_hash, "supersecurepassword");

    // Session cookie issued by setup works immediately on /auth/me
    let (status, me) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "alice");

    // 5. Duplicate setup attempt is locked out with 409 Conflict (even without cookie)
    app.cookie = None;
    let (status, err) = app
        .post_json(
            "/api/v1/auth/setup",
            json!({
                "username": "attacker",
                "password": "anothervalidpassword"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(err["error"]
        .as_str()
        .unwrap()
        .contains("already completed"));

    let (user_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(app.pool())
        .await
        .unwrap();
    assert_eq!(user_count, 1);

    // Unauthenticated /auth/status now reports setup complete
    let (status, after_status) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_status["needs_setup"], false);
    assert_eq!(after_status["authenticated"], false);
    assert!(after_status["user"].is_null());
}

#[tokio::test]
async fn test_auth_login_me_and_logout_session_lifecycle() {
    let mut app = setup_app().await;

    // 1. Seed initial user through /auth/setup -> Session A
    let setup_resp = app
        .post_raw(
            "/api/v1/auth/setup",
            json!({
                "username": "sam",
                "password": "CorrectHorseBattery!",
                "display_name": "Jane Doe"
            }),
        )
        .await;
    assert_eq!(setup_resp.status(), StatusCode::OK);
    let session_a = app.set_cookie_from_response(&setup_resp);

    // 2. Verify /auth/me and /auth/status with Session A
    let (status, me) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "sam");
    assert_eq!(me["display_name"], "Jane Doe");
    assert!(me.get("password_hash").is_none());

    let (status, auth_status) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(auth_status["needs_setup"], false);
    assert_eq!(auth_status["authenticated"], true);
    assert_eq!(auth_status["user"]["username"], "sam");
    assert!(auth_status["user"].get("password_hash").is_none());

    // 3. Login failure cases (without sending any cookie)
    app.cookie = None;

    let (status, unknown_err) = app
        .post_json(
            "/api/v1/auth/login",
            json!({
                "username": "nobody",
                "password": "CorrectHorseBattery!"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, wrong_pw_err) = app
        .post_json(
            "/api/v1/auth/login",
            json!({
                "username": "sam",
                "password": "WrongPassword123!"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Identical error message prevents username enumeration
    assert_eq!(unknown_err["error"], wrong_pw_err["error"]);

    // 4. Valid login (mixed-case + whitespace username) issues a distinct Session B
    let login_resp = app
        .post_raw(
            "/api/v1/auth/login",
            json!({
                "username": "  SAM  ",
                "password": "CorrectHorseBattery!"
            }),
        )
        .await;
    assert_eq!(login_resp.status(), StatusCode::OK);
    let session_b = app.set_cookie_from_response(&login_resp);
    let login_user = read_json(login_resp).await;
    assert_eq!(login_user["username"], "sam");
    assert!(login_user.get("password_hash").is_none());
    assert_ne!(session_b, session_a);

    let (status, me_b) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me_b["username"], "sam");

    // 5. Logout invalidates Session B in DB and returns a clearing Set-Cookie header
    let logout_resp = app.request(Method::POST, "/api/v1/auth/logout", None).await;
    assert_eq!(logout_resp.status(), StatusCode::OK);
    let clear_cookie = logout_resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("clearing Set-Cookie header on logout")
        .to_str()
        .unwrap()
        .to_string();
    assert!(clear_cookie.starts_with(&format!("{SESSION_COOKIE_NAME}=;")));
    assert!(clear_cookie.contains("Max-Age=0"));
    assert_eq!(read_json(logout_resp).await["ok"], true);

    // 6. Replaying invalidated Session B fails on protected endpoints and /auth/status
    app.cookie = Some(session_b);
    let (status, _) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = app.get_json("/api/v1/accounts").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, after_logout_status) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_logout_status["authenticated"], false);
    assert!(after_logout_status["user"].is_null());

    // 7. Session A (separate browser/device) remains valid until it logs out itself
    app.cookie = Some(session_a.clone());
    let (status, me_a) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me_a["username"], "sam");

    let (status, _) = app.post_empty("/api/v1/auth/logout").await;
    assert_eq!(status, StatusCode::OK);
    app.cookie = Some(session_a);
    let (status, _) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_auth_change_password_validation_and_relogin() {
    let mut app = setup_app().await;

    let setup_resp = app
        .post_raw(
            "/api/v1/auth/setup",
            json!({
                "username": "sam",
                "password": "InitialPassword!1"
            }),
        )
        .await;
    assert_eq!(setup_resp.status(), StatusCode::OK);
    app.set_cookie_from_response(&setup_resp);

    // 1. Reject incorrect current password -> 400 Bad Request
    let (status, err) = app
        .post_json(
            "/api/v1/auth/password",
            json!({
                "current_password": "NotTheCurrentPassword",
                "new_password": "BrandNewPassword!2"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().unwrap().contains("incorrect"));

    // 2. Reject valid current password when new password is too short (< 8 chars) -> 400
    let (status, err) = app
        .post_json(
            "/api/v1/auth/password",
            json!({
                "current_password": "InitialPassword!1",
                "new_password": "short7!"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().unwrap().contains("8 characters"));

    // 3. Change password with valid current + new passwords -> 200 OK
    let (status, body) = app
        .post_json(
            "/api/v1/auth/password",
            json!({
                "current_password": "InitialPassword!1",
                "new_password": "BrandNewPassword!2"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], true);

    // 4. Old password is now rejected at /auth/login
    app.cookie = None;
    let (status, _) = app
        .post_json(
            "/api/v1/auth/login",
            json!({
                "username": "sam",
                "password": "InitialPassword!1"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 5. New password logs in and issues a working session cookie
    let login_resp = app
        .post_raw(
            "/api/v1/auth/login",
            json!({
                "username": "sam",
                "password": "BrandNewPassword!2"
            }),
        )
        .await;
    assert_eq!(login_resp.status(), StatusCode::OK);
    app.set_cookie_from_response(&login_resp);

    let (status, me) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "sam");
}

#[tokio::test]
async fn test_expired_session_token_is_rejected() {
    let app = setup_authenticated_app().await;

    // 1. Sanity check: fresh session works before expiration
    let (status, me) = app.get_json("/api/v1/auth/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "sam");

    // 2. Backdate session expires_at into the past
    let expired_at = (Utc::now() - Duration::hours(1)).to_rfc3339();
    let updated = sqlx::query("UPDATE sessions SET expires_at = ?1")
        .bind(&expired_at)
        .execute(app.pool())
        .await
        .unwrap();
    assert_eq!(updated.rows_affected(), 1);

    // 3. Expired session must be rejected by both AuthUser and IntegrationAuth
    for path in [
        "/api/v1/auth/me",
        "/api/v1/accounts",
        "/api/v1/integrations/home-assistant/summary",
    ] {
        let (status, _) = app.get_json(path).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "expired session should be rejected on {path}"
        );
    }

    // 4. /auth/status treats expired session as unauthenticated
    let (status, auth_status) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(auth_status["needs_setup"], false);
    assert_eq!(auth_status["authenticated"], false);
    assert!(auth_status["user"].is_null());
}

#[tokio::test]
async fn test_bearer_api_tokens_lifecycle_scope_isolation_and_revocation() {
    let app = setup_authenticated_app().await;

    // 1. Reject blank / whitespace-only token name
    let (status, err) = app
        .post_json("/api/v1/auth/tokens", json!({ "name": "   " }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().unwrap().contains("required"));

    // 2. Create a Bearer API token
    let (status, created) = app
        .post_json(
            "/api/v1/auth/tokens",
            json!({ "name": "Home Assistant Dashboard" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let token_id = created["id"].as_str().unwrap().to_string();
    let raw_token = created["raw_token"].as_str().unwrap().to_string();
    let token_prefix = created["token_prefix"].as_str().unwrap();
    assert!(raw_token.starts_with("hbt_"));
    assert_eq!(token_prefix, &raw_token[..12]);
    assert_eq!(created["name"], "Home Assistant Dashboard");
    assert_eq!(created["scopes"], "home_assistant:read");

    // Raw token must never be stored in SQLite; only its SHA-256 hash is persisted
    let (stored_hash,): (String,) =
        sqlx::query_as("SELECT token_hash FROM api_tokens WHERE id = ?1")
            .bind(&token_id)
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert_eq!(stored_hash, sha256_hex(&raw_token));
    assert_ne!(stored_hash, raw_token);

    // 3. Listing tokens omits token_hash and raw_token; last_used_at starts null
    let (status, list_before) = app.get_json("/api/v1/auth/tokens").await;
    assert_eq!(status, StatusCode::OK);
    let rows = list_before.as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], token_id);
    assert_eq!(rows[0]["token_prefix"], token_prefix);
    assert!(rows[0].get("token_hash").is_none());
    assert!(rows[0].get("raw_token").is_none());
    assert!(rows[0]["last_used_at"].is_null());

    // 4. Valid Bearer token accesses /integrations/home-assistant/summary and updates last_used_at
    let (status, summary) = app
        .get_bearer_json("/api/v1/integrations/home-assistant/summary", &raw_token)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(summary.get("net_worth_dollars").is_some());

    let (status, list_after) = app.get_json("/api/v1/auth/tokens").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        list_after[0]["last_used_at"].is_string(),
        "using a Bearer token should record last_used_at"
    );

    // IntegrationAuth also permits an authenticated session cookie (without Bearer header)
    let (status, _) = app
        .get_json("/api/v1/integrations/home-assistant/summary")
        .await;
    assert_eq!(status, StatusCode::OK);

    // 5. Invalid / malformed Bearer headers return 401 Unauthorized
    let (status, _) = app
        .get_bearer_json(
            "/api/v1/integrations/home-assistant/summary",
            "hbt_invalid_unknown_token",
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Raw session token passed as Bearer must not authenticate as an API token
    let raw_session_token = app
        .cookie
        .as_deref()
        .unwrap()
        .strip_prefix(&format!("{SESSION_COOKIE_NAME}="))
        .unwrap();
    let (status, _) = app
        .get_bearer_json(
            "/api/v1/integrations/home-assistant/summary",
            raw_session_token,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    for bad_header in ["Bearer ", "Basic dXNlcjpwYXNz", &raw_token] {
        let req = Request::builder()
            .method(Method::GET)
            .uri("/api/v1/integrations/home-assistant/summary")
            .header(header::AUTHORIZATION, bad_header)
            .body(Body::empty())
            .unwrap();
        let resp = app.send(req).await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "expected 401 for malformed Authorization header '{bad_header}'"
        );
    }

    // 6. Security boundary: Bearer API token must NOT unlock session-only AuthUser routes
    for session_only_path in [
        "/api/v1/auth/me",
        "/api/v1/accounts",
        "/api/v1/transactions",
        "/api/v1/ai/status",
        "/api/v1/integrations/system",
    ] {
        let (status, _) = app.get_bearer_json(session_only_path, &raw_token).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "Bearer API token must be rejected on session-only route {session_only_path}"
        );
    }

    // 7. Cross-user isolation: primary user cannot revoke another user's token
    sqlx::query(
        "INSERT INTO users (id, username, password_hash, display_name) VALUES ('other-user', 'other', 'placeholder', 'Other')",
    )
    .execute(app.pool())
    .await
    .unwrap();
    let (other_token_id, _, other_raw_token) =
        create_api_token(app.pool(), "other-user", "Other HA", "home_assistant:read")
            .await
            .unwrap();

    let (status, _) = app
        .delete_json(&format!("/api/v1/auth/tokens/{other_token_id}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Other user's token must still work after failed cross-user revocation
    let (status, _) = app
        .get_bearer_json(
            "/api/v1/integrations/home-assistant/summary",
            &other_raw_token,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // 8. Revoking own token succeeds and immediately invalidates Bearer access
    let (status, del_body) = app
        .delete_json(&format!("/api/v1/auth/tokens/{token_id}"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(del_body["ok"], true);

    let (status, list_revoked) = app.get_json("/api/v1/auth/tokens").await;
    assert_eq!(status, StatusCode::OK);
    assert!(list_revoked.as_array().unwrap().is_empty());

    let (status, _) = app
        .get_bearer_json("/api/v1/integrations/home-assistant/summary", &raw_token)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Revoking an already-revoked or unknown token returns 404 Not Found
    let (status, _) = app
        .delete_json(&format!("/api/v1/auth/tokens/{token_id}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = app.delete_json("/api/v1/auth/tokens/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
