//! Shared test harness for HomeBudget backend integration tests.
//!
//! Each test gets an isolated [`TempDir`]-backed SQLite database initialized with all
//! embedded migrations and starter seeds via [`homebudget::db::init_db`], paired with
//! the full production Axum [`Router`] invoked in-process via [`tower::ServiceExt::oneshot`].
//!
//! # Fast authentication vs. real Argon2 tests
//!
//! - Use [`setup_authenticated_app`] for non-auth tests: it inserts a test user row
//!   directly into `users` (bypassing debug-mode Argon2 hashing, which otherwise takes
//!   ~300–350ms per test) and creates a real session via [`homebudget::auth::create_session`].
//!   All HTTP requests still go through the real `AuthUser` cookie extractor and SQLite
//!   session lookup.
//! - Use [`setup_app`] for auth-specific tests (initial setup, login, password hashing,
//!   401 checks) that need an uninitialized database or real Argon2 password hashing.

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::response::Response;
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tempfile::TempDir;
use tower::ServiceExt;
use uuid::Uuid;

use homebudget::api::build_router;
use homebudget::auth::{create_session, SESSION_COOKIE_NAME};
use homebudget::config::AppConfig;
use homebudget::db::init_db;
use homebudget::AppState;

/// Default test configuration pointing at an isolated `data_dir`.
pub fn test_config(data_dir: PathBuf) -> AppConfig {
    let frontend_dir = data_dir.join("no_frontend");
    AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        data_dir,
        frontend_dir,
        cookie_secure: false,
        watch_interval_secs: 60,
        ai_provider: None,
        gemini_api_key: None,
        gemini_model_override: None,
        openai_base_url: None,
        openai_api_key: None,
        openai_model: None,
    }
}

/// Isolated integration test application backed by a temporary SQLite database.
///
/// Holding [`TempDir`] inside `TestApp` ensures the database and archive files live
/// for the full duration of the test and are automatically cleaned up on drop.
pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub cookie: Option<String>,
    _tmp: TempDir,
}

/// Spins up a fresh, unauthenticated [`TestApp`] with an empty `users` table.
///
/// Prefer this when testing `/api/v1/auth/setup`, `/auth/status`, login/logout,
/// real Argon2 hashing, or unauthenticated `401` enforcement.
pub async fn setup_app() -> TestApp {
    let tmp = TempDir::new().expect("create temp dir");
    let config = test_config(tmp.path().to_path_buf());
    let pool = init_db(&config).await.expect("init test db");
    let state = AppState::new(pool, config);
    let router = build_router(state.clone());
    TestApp {
        router,
        state,
        cookie: None,
        _tmp: tmp,
    }
}

/// Spins up an authenticated [`TestApp`] by inserting a test user and real session
/// directly into SQLite (bypassing slow debug-mode Argon2 hashing).
pub async fn setup_authenticated_app() -> TestApp {
    let mut app = setup_app().await;
    let user_id = Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, display_name) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(&user_id)
    .bind("sam")
    .bind("test-placeholder-hash-no-argon2")
    .bind("Jane Doe")
    .execute(app.pool())
    .await
    .expect("seed test user");

    let raw_token = create_session(app.pool(), &user_id)
        .await
        .expect("create test session");
    app.cookie = Some(format!("{SESSION_COOKIE_NAME}={raw_token}"));
    app
}

/// Collects an Axum response body and parses it as JSON (falling back to `{ "raw": ... }`).
pub async fn read_json(resp: Response) -> Value {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes();
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }))
}

impl TestApp {
    /// Returns a reference to the test SQLite connection pool.
    pub fn pool(&self) -> &SqlitePool {
        &self.state.pool
    }

    /// Extracts the `hb_session=...` pair from a `Set-Cookie` header and stores it
    /// on this `TestApp` for subsequent requests.
    pub fn set_cookie_from_response(&mut self, resp: &Response) -> String {
        let cookie = resp
            .headers()
            .get(header::SET_COOKIE)
            .expect("Set-Cookie header")
            .to_str()
            .expect("valid Set-Cookie header")
            .split(';')
            .next()
            .expect("cookie key=value pair")
            .to_string();
        self.cookie = Some(cookie.clone());
        cookie
    }

    /// Sends a pre-built HTTP request through the router via `oneshot`.
    pub async fn send(&self, req: Request<Body>) -> Response {
        self.router
            .clone()
            .oneshot(req)
            .await
            .expect("router oneshot")
    }

    /// Builds and sends an HTTP request, automatically attaching the stored session
    /// cookie (if present) and JSON content-type/body when `body` is `Some`.
    pub async fn request(&self, method: Method, uri: &str, body: Option<Value>) -> Response {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(cookie) = &self.cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        let req = match body {
            Some(payload) => builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .expect("build json request"),
            None => builder.body(Body::empty()).expect("build empty request"),
        };
        self.send(req).await
    }

    /// Sends a `GET` request and returns the raw [`Response`] (useful for inspecting headers).
    pub async fn get_raw(&self, uri: &str) -> Response {
        self.request(Method::GET, uri, None).await
    }

    /// Sends a JSON `POST` request and returns the raw [`Response`] (useful for `Set-Cookie` or SSE).
    pub async fn post_raw(&self, uri: &str, body: Value) -> Response {
        self.request(Method::POST, uri, Some(body)).await
    }

    /// Sends a `GET` request and parses the response body as JSON.
    pub async fn get_json(&self, uri: &str) -> (StatusCode, Value) {
        let resp = self.request(Method::GET, uri, None).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Sends a `GET` request authenticated exclusively with an `Authorization: Bearer` token
    /// (intentionally omitting any session cookie).
    pub async fn get_bearer_json(&self, uri: &str, raw_token: &str) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {raw_token}"))
            .body(Body::empty())
            .expect("build bearer request");
        let resp = self.send(req).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Sends a JSON `POST` request and parses the response body as JSON.
    pub async fn post_json(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        let resp = self.request(Method::POST, uri, Some(body)).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Sends a `POST` request with an empty body and parses the response body as JSON.
    pub async fn post_empty(&self, uri: &str) -> (StatusCode, Value) {
        let resp = self.request(Method::POST, uri, None).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Sends a JSON `PUT` request and parses the response body as JSON.
    pub async fn put_json(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        let resp = self.request(Method::PUT, uri, Some(body)).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Sends a JSON `PATCH` request and parses the response body as JSON.
    pub async fn patch_json(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        let resp = self.request(Method::PATCH, uri, Some(body)).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Sends a `DELETE` request and parses the response body as JSON.
    pub async fn delete_json(&self, uri: &str) -> (StatusCode, Value) {
        let resp = self.request(Method::DELETE, uri, None).await;
        let status = resp.status();
        (status, read_json(resp).await)
    }

    /// Creates an account through `POST /api/v1/accounts` (preserving initial balance
    /// snapshot creation and account-class derivation) and returns its ID.
    pub async fn seed_account(
        &self,
        name: &str,
        institution: &str,
        account_type: &str,
        current_balance_cents: i64,
    ) -> String {
        let (status, body) = self
            .post_json(
                "/api/v1/accounts",
                json!({
                    "name": name,
                    "institution": institution,
                    "account_type": account_type,
                    "current_balance_cents": current_balance_cents,
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "seed_account failed: {body}");
        body["id"]
            .as_str()
            .expect("account id in response")
            .to_string()
    }

    /// Looks up a seeded category's UUID by exact name.
    pub async fn category_id(&self, name: &str) -> String {
        let (id,): (String,) = sqlx::query_as("SELECT id FROM categories WHERE name = ?1")
            .bind(name)
            .fetch_one(self.pool())
            .await
            .unwrap_or_else(|e| panic!("missing category '{name}': {e}"));
        id
    }

    /// Inserts a transaction row directly into SQLite and returns its ID.
    pub async fn seed_tx(&self, tx: SeedTx<'_>) -> String {
        let id = tx
            .id
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let raw_description = tx.raw_description.unwrap_or(tx.merchant);
        sqlx::query(
            r#"
            INSERT INTO transactions (
                id, account_id, tx_date, merchant, raw_description, amount_cents,
                category_id, is_transfer, is_excluded, notes, document_id
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
        )
        .bind(&id)
        .bind(tx.account_id)
        .bind(tx.tx_date)
        .bind(tx.merchant)
        .bind(raw_description)
        .bind(tx.amount_cents)
        .bind(tx.category_id)
        .bind(i64::from(tx.is_transfer))
        .bind(i64::from(tx.is_excluded))
        .bind(tx.notes)
        .bind(tx.document_id)
        .execute(self.pool())
        .await
        .expect("seed transaction");
        id
    }
}

/// Builder for seeding a transaction row with [`TestApp::seed_tx`].
pub struct SeedTx<'a> {
    id: Option<&'a str>,
    account_id: &'a str,
    tx_date: &'a str,
    merchant: &'a str,
    raw_description: Option<&'a str>,
    amount_cents: i64,
    category_id: Option<&'a str>,
    is_transfer: bool,
    is_excluded: bool,
    notes: &'a str,
    document_id: Option<&'a str>,
}

impl<'a> SeedTx<'a> {
    pub fn new(account_id: &'a str, tx_date: &'a str, merchant: &'a str, amount_cents: i64) -> Self {
        Self {
            id: None,
            account_id,
            tx_date,
            merchant,
            raw_description: None,
            amount_cents,
            category_id: None,
            is_transfer: false,
            is_excluded: false,
            notes: "",
            document_id: None,
        }
    }

    pub fn id(mut self, id: &'a str) -> Self {
        self.id = Some(id);
        self
    }

    pub fn raw_description(mut self, raw_description: &'a str) -> Self {
        self.raw_description = Some(raw_description);
        self
    }

    pub fn category(mut self, category_id: &'a str) -> Self {
        self.category_id = Some(category_id);
        self
    }

    pub fn category_opt(mut self, category_id: Option<&'a str>) -> Self {
        self.category_id = category_id;
        self
    }

    pub fn transfer(mut self) -> Self {
        self.is_transfer = true;
        self
    }

    pub fn transfer_if(mut self, is_transfer: bool) -> Self {
        self.is_transfer = is_transfer;
        self
    }

    pub fn excluded(mut self) -> Self {
        self.is_excluded = true;
        self
    }

    pub fn notes(mut self, notes: &'a str) -> Self {
        self.notes = notes;
        self
    }

    pub fn document(mut self, document_id: &'a str) -> Self {
        self.document_id = Some(document_id);
        self
    }
}
