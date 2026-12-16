use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

use homebudget::api::build_router;
use homebudget::config::AppConfig;
use homebudget::db::init_db;
use homebudget::services::ingestion::ingest_file_bytes;
use homebudget::watcher::scan_inbox_once;
use homebudget::AppState;

async fn setup_test_app() -> (axum::Router, AppState, TempDir) {
    let tmp = TempDir::new().expect("temp dir");
    let config = AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        data_dir: tmp.path().to_path_buf(),
        frontend_dir: tmp.path().join("no_frontend"),
        cookie_secure: false,
        watch_interval_secs: 60,
        ai_provider: None,
        gemini_api_key: None,
        gemini_model_override: None,
        openai_base_url: None,
        openai_api_key: None,
        openai_model: None,
    };
    let pool = init_db(&config).await.expect("init db");
    let state = AppState::new(pool, config);
    let router = build_router(state.clone());
    (router, state, tmp)
}

async fn read_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }))
}

#[tokio::test]
async fn test_full_auth_ledger_ingestion_and_ha_flow() {
    let (app, state, _tmp) = setup_test_app().await;

    // 1. Health check (public)
    let res = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 2. Auth status -> needs_setup = true
    let res = app
        .clone()
        .oneshot(Request::builder().uri("/api/v1/auth/status").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let body = read_json(res).await;
    assert_eq!(body["needs_setup"], true);

    // 3. Initial admin setup -> returns Set-Cookie
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Jane Doe"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .expect("session cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 4. Create checking & credit card accounts
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Chase Sapphire",
                        "institution": "Chase",
                        "account_type": "credit_card",
                        "last_four": "4821",
                        "current_balance_cents": 150000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cc_acct = read_json(res).await;
    let cc_id = cc_acct["id"].as_str().unwrap().to_string();
    assert_eq!(cc_acct["account_class"], "liability");

    // 5. Ingest a Chase CSV deterministically into staging queue
    let csv_bytes = b"Transaction Date,Post Date,Description,Category,Type,Amount\n2026-12-02,2026-12-03,TRADER JOE'S #123,Groceries,Sale,-94.25\n2026-12-05,2026-12-06,PAYMENT THANK YOU - WEB,,Payment,1000.00\n";
    let doc = ingest_file_bytes(
        &state.pool,
        &state.config,
        "chase_dec.csv",
        csv_bytes,
        "upload",
        Some(cc_id.clone()),
    )
    .await
    .expect("ingest csv");
    assert_eq!(doc.status, "staged");
    let staged_payload: Value =
        serde_json::from_str(doc.staged_payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(staged_payload["transactions"].as_array().unwrap().len(), 2);
    // Starter rule should auto-categorize Trader Joe's as Groceries & Payment as transfer!
    assert_eq!(staged_payload["transactions"][0]["category_name"], "Groceries");
    assert_eq!(staged_payload["transactions"][1]["is_transfer"], true);

    // 6. Commit staged document via REST API
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/inbox/{}/commit", doc.id))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "account_id": cc_id,
                        "payload": staged_payload,
                        "record_balance_snapshot": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let commit_body = read_json(res).await;
    assert_eq!(commit_body["transactions_inserted"], 2);

    // 7. Verify Monthly Overview excludes credit card payment transfer from spending
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/dashboard/overview?month=2026-12")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ov = read_json(res).await;
    assert_eq!(ov["spending_cents"], 9425);
    assert_eq!(ov["income_cents"], 0); // Payment transfer excluded!

    // 8. Test watched inbox folder scanner with a paystub .txt drop
    let paystub_txt = "ACME CORP\nEARNINGS STATEMENT\nPay Date: 12/15/2026\nGross Pay $5,000.00\nFederal Income Tax $800.00\n401(k) Pre-Tax $500.00\nNet Pay $3,200.00\n";
    std::fs::write(state.config.inbox_dir().join("paystub_dec.txt"), paystub_txt).unwrap();
    let ingested = scan_inbox_once(&state.pool, &state.config).await.unwrap();
    assert_eq!(ingested, 1);

    // 9. Create API token & hit Home Assistant integration endpoint using Bearer auth
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/tokens")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "name": "Home Assistant Pi" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let tok_body = read_json(res).await;
    let raw_token = tok_body["raw_token"].as_str().unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/integrations/home-assistant/summary")
                .header(header::AUTHORIZATION, format!("Bearer {raw_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ha_body = read_json(res).await;
    assert_eq!(ha_body["pending_inbox_documents"], 1);
    assert_eq!(ha_body["total_liabilities_dollars"], 1500.0);
}

#[tokio::test]
async fn test_dashboard_overview_timeframes() {
    let (app, state, _tmp) = setup_test_app().await;

    // Setup admin session
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Jane Doe"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .expect("session cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // Create checking account
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Main Checking",
                        "institution": "Chase",
                        "account_type": "checking",
                        "current_balance_cents": 2_000_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let acct = read_json(res).await;
    let acct_id = acct["id"].as_str().unwrap().to_string();

    // Find Groceries category and set $500/mo budget
    let (groceries_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Groceries'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    sqlx::query("UPDATE categories SET monthly_budget_cents = 50000 WHERE id = ?1")
        .bind(&groceries_id)
        .execute(&state.pool)
        .await
        .unwrap();

    // Seed balance snapshots across 2025-2026
    for (snap_date, bal) in [
        ("2025-12-28", 1_000_000i64),
        ("2026-09-28", 1_500_000i64),
        ("2026-11-28", 1_800_000i64),
        ("2026-12-15", 2_000_000i64),
    ] {
        sqlx::query(
            "INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source) VALUES (?1, ?2, ?3, ?4, 'manual')",
        )
        .bind(format!("snap-{snap_date}"))
        .bind(&acct_id)
        .bind(snap_date)
        .bind(bal)
        .execute(&state.pool)
        .await
        .unwrap();
    }

    // Seed transactions across 2025 & 2026 (plus an internal transfer that must be excluded)
    let tx_rows: &[(&str, &str, i64, Option<&str>, i64)] = &[
        ("2025-06-15", "Payroll", 400_000, None, 0),
        ("2025-06-18", "Trader Joe's", -40_000, Some(&groceries_id), 0),
        ("2025-11-10", "Payroll", 450_000, None, 0),
        ("2025-11-12", "Trader Joe's", -45_000, Some(&groceries_id), 0),
        ("2026-02-10", "Payroll", 500_000, None, 0),
        ("2026-02-14", "Whole Foods", -50_000, Some(&groceries_id), 0),
        ("2026-07-10", "Payroll", 500_000, None, 0),
        ("2026-07-15", "Trader Joe's", -60_000, Some(&groceries_id), 0),
        ("2026-10-10", "Payroll", 500_000, None, 0),
        ("2026-10-12", "Trader Joe's", -50_000, Some(&groceries_id), 0),
        ("2026-11-10", "Payroll", 500_000, None, 0),
        ("2026-11-15", "Whole Foods", -55_000, Some(&groceries_id), 0),
        ("2026-12-10", "Payroll", 600_000, None, 0),
        ("2026-12-11", "Trader Joe's", -65_000, Some(&groceries_id), 0),
        ("2026-12-12", "Card Payment", -100_000, None, 1),
    ];

    for (idx, (dt, merchant, amt, cat_id, is_transfer)) in tx_rows.iter().enumerate() {
        sqlx::query(
            r#"
            INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer)
            VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7)
            "#,
        )
        .bind(format!("tx-{idx}"))
        .bind(&acct_id)
        .bind(dt)
        .bind(merchant)
        .bind(amt)
        .bind(cat_id)
        .bind(is_transfer)
        .execute(&state.pool)
        .await
        .unwrap();
    }

    let get_overview = |uri: String| {
        let app = app.clone();
        let cookie = cookie.clone();
        async move {
            let res = app
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header(header::COOKIE, &cookie)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = res.status();
            let body = read_json(res).await;
            (status, body)
        }
    };

    // 1. Default 1M (Dec 2026)
    let (st, m1) = get_overview("/api/v1/dashboard/overview?timeframe=month&month=2026-12".into()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m1["timeframe"], "month");
    assert_eq!(m1["income_cents"], 600_000);
    assert_eq!(m1["spending_cents"], 65_000);
    assert_eq!(m1["prev_month_spending_cents"], 55_000);
    assert_eq!(m1["monthly_trends"].as_array().unwrap().len(), 12);
    assert_eq!(m1["net_worth_trend"].as_array().unwrap().len(), 12);
    assert_eq!(m1["net_worth"]["period_change_cents"], 200_000);
    assert_eq!(m1["spending_by_category"][0]["budget_cents"], 50_000);
    assert_eq!(m1["timeframe_summaries"].as_array().unwrap().len(), 6);

    // 2. 3M (Oct–Dec 2026)
    let (st, m3) = get_overview("/api/v1/dashboard/overview?timeframe=3m&month=2026-12".into()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m3["timeframe"], "3m");
    assert_eq!(m3["month_count"], 3);
    assert_eq!(m3["active_month_count"], 3);
    assert_eq!(m3["income_cents"], 1_600_000);
    assert_eq!(m3["spending_cents"], 170_000);
    assert_eq!(m3["prev_month_spending_cents"], 60_000); // Jul 2026 in prior 3M
    assert_eq!(m3["monthly_trends"].as_array().unwrap().len(), 3);
    assert_eq!(m3["spending_by_category"][0]["budget_cents"], 150_000); // 3 * 50,000
    assert_eq!(m3["net_worth"]["period_change_cents"], 500_000); // $20k - $15k

    // 3. 6M (Jul–Dec 2026)
    let (st, m6) = get_overview("/api/v1/dashboard/overview?timeframe=6m&month=2026-12".into()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m6["month_count"], 6);
    assert_eq!(m6["active_month_count"], 4);
    assert_eq!(m6["spending_cents"], 230_000);
    assert_eq!(m6["avg_monthly_spending_cents"], 230_000 / 4);
    assert_eq!(m6["monthly_trends"].as_array().unwrap().len(), 6);

    // 4. YTD (Jan–Dec 2026) vs 2025 YTD
    let (st, ytd) = get_overview("/api/v1/dashboard/overview?timeframe=ytd&month=2026-12".into()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ytd["timeframe"], "ytd");
    assert_eq!(ytd["income_cents"], 2_600_000);
    assert_eq!(ytd["spending_cents"], 280_000);
    assert_eq!(ytd["prev_month_spending_cents"], 85_000); // 2025 spending
    assert_eq!(ytd["net_worth"]["period_change_cents"], 1_000_000); // $20k - $10k

    // 5. All Time (2025-06 through 2026-12)
    let (st, all) = get_overview("/api/v1/dashboard/overview?timeframe=all&month=2026-12".into()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(all["timeframe"], "all");
    assert_eq!(all["start_date"], "2025-06-01");
    assert_eq!(all["end_date"], "2026-12-31");
    assert_eq!(all["month_count"], 19);
    assert_eq!(all["income_cents"], 3_450_000);
    assert_eq!(all["spending_cents"], 365_000);
    assert!(all["comparison_label"].is_null());
    assert_eq!(all["net_worth"]["period_change_cents"], 1_000_000);
    assert_eq!(all["monthly_trends"].as_array().unwrap().len(), 19);

    // 6. Custom Range (Oct–Nov 2026)
    let (st, cust) = get_overview(
        "/api/v1/dashboard/overview?timeframe=custom&start=2026-10-01&end=2026-11-30".into(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cust["timeframe"], "custom");
    assert_eq!(cust["spending_cents"], 105_000);
    assert_eq!(cust["income_cents"], 1_000_000);
    assert_eq!(cust["monthly_trends"].as_array().unwrap().len(), 2);

    // 7. Validation errors return 400
    let (st, _) = get_overview("/api/v1/dashboard/overview?timeframe=bogus".into()).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = get_overview(
        "/api/v1/dashboard/overview?timeframe=custom&start=2026-12-15&end=2026-12-01".into(),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 8. Verify Transactions drill-down filters match Overview totals exactly
    // Add an uncategorized expense and an excluded expense in Dec 2026
    sqlx::query(
        r#"
        INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer, is_excluded)
        VALUES
            ('tx-uncat', ?1, '2026-12-14', 'Corner Market', 'Corner Market', -1234, NULL, 0, 0),
            ('tx-excl', ?1, '2026-12-14', 'Excluded Charge', 'Excluded Charge', -9999, ?2, 0, 1)
        "#,
    )
    .bind(&acct_id)
    .bind(&groceries_id)
    .execute(&state.pool)
    .await
    .unwrap();

    // Category + 3M date range + expenses only + exclude excluded/transfers -> matches exact 3M Groceries total
    let (st, tx_cat) = get_overview(format!(
        "/api/v1/transactions?category_id={groceries_id}&from_date=2026-10-01&to_date=2026-12-31&direction=expense&include_transfers=false&include_excluded=false"
    ))
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_cat["total"], 3);
    assert_eq!(tx_cat["total_outflow_cents"], 170_000);
    assert_eq!(tx_cat["total_inflow_cents"], 0);

    // Uncategorized (__uncategorized__) drill-down matches NULL category_id only
    let (st, tx_uncat) = get_overview(
        "/api/v1/transactions?category_id=__uncategorized__&from_date=2026-01-01&to_date=2026-12-31&direction=expense&include_transfers=false&include_excluded=false"
            .into(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_uncat["total"], 1);
    assert_eq!(tx_uncat["total_outflow_cents"], 1234);

    // Exact merchant drill-down over 2026 YTD
    let (st, tx_merch) = get_overview(
        "/api/v1/transactions?merchant=Trader%20Joe%27s&from_date=2026-01-01&to_date=2026-12-31&direction=expense&include_transfers=false&include_excluded=false"
            .into(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_merch["total"], 3); // Jul, Oct, Dec 2026
    assert_eq!(tx_merch["total_outflow_cents"], 175_000);

    // Income-only drill-down over 3M
    let (st, tx_inc) = get_overview(
        "/api/v1/transactions?from_date=2026-10-01&to_date=2026-12-31&direction=income&include_transfers=false&include_excluded=false"
            .into(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_inc["total"], 3);
    assert_eq!(tx_inc["total_inflow_cents"], 1_600_000);
    assert_eq!(tx_inc["total_outflow_cents"], 0);

    // Invalid direction returns 400
    let (st, _) = get_overview("/api/v1/transactions?direction=sideways".into()).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_rule_editing_and_similar_transaction_propagation() {
    let (app, state, _tmp) = setup_test_app().await;

    // Setup admin session
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Jane Doe"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .expect("session cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 1. Edit an existing starter rule (Fuel & Transit) including match_type, match_field, pattern, priority, and clearing set_is_transfer
    let (fuel_rule_id,): (String,) =
        sqlx::query_as("SELECT id FROM categorization_rules WHERE name = 'Fuel & Transit'")
            .fetch_one(&state.pool)
            .await
            .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/rules/{fuel_rule_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Fuel & Transit (Updated)",
                        "priority": 45,
                        "match_field": "any",
                        "match_type": "regex",
                        "match_pattern": "(?i)(costco\\s*gas|shell\\s*oil|exxon)",
                        "set_is_transfer": null,
                        "is_active": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let edited_rule = read_json(res).await;
    assert_eq!(edited_rule["name"], "Fuel & Transit (Updated)");
    assert_eq!(edited_rule["priority"], 45);
    assert_eq!(edited_rule["match_field"], "any");
    assert_eq!(edited_rule["match_type"], "regex");
    assert!(edited_rule["set_is_transfer"].is_null());

    // Invalid regex rejected with 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/rules/{fuel_rule_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "match_type": "regex",
                        "match_pattern": "(unclosed"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 2. Test updating one Costco Gas transaction discovers & propagates to other Costco Gas transactions (without touching Costco Whse)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Visa Card",
                        "institution": "UWCU",
                        "account_type": "credit_card",
                        "current_balance_cents": 50_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let acct_id = read_json(res).await["id"].as_str().unwrap().to_string();

    let (fuel_cat_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Transportation & Fuel'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let (groc_cat_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Groceries'")
            .fetch_one(&state.pool)
            .await
            .unwrap();

    for (id, dt, merchant, raw_desc, cat_id) in [
        ("cg-1", "2026-11-05", "Costco Gas #2231", "COSTCO GAS #2231 SPRINGFIELD TN", None),
        ("cg-2", "2026-11-19", "Costco Gas #0817", "COSTCO GAS #0817 SHELBYVILLE TN", None),
        ("cg-3", "2026-12-03", "COSTCO GAS #2231 SPRINGFIELD TN", "COSTCO GAS #2231 SPRINGFIELD TN", Some(groc_cat_id.as_str())),
        ("cw-1", "2026-12-04", "Costco Whse #2231", "COSTCO WHSE #2231 SPRINGFIELD TN", Some(groc_cat_id.as_str())),
    ] {
        sqlx::query(
            r#"
            INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer)
            VALUES (?1, ?2, ?3, ?4, ?5, -4500, ?6, 0)
            "#,
        )
        .bind(id)
        .bind(&acct_id)
        .bind(dt)
        .bind(merchant)
        .bind(raw_desc)
        .bind(cat_id)
        .execute(&state.pool)
        .await
        .unwrap();
    }

    // Update cg-1 -> reports 2 matching sibling Costco Gas transactions (1 uncategorized, 1 in Groceries)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri("/api/v1/transactions/cg-1")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "category_id": fuel_cat_id }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let upd = read_json(res).await;
    assert_eq!(upd["category_id"], fuel_cat_id);
    assert_eq!(upd["similar_applied_count"], 0);
    assert_eq!(upd["similar_matches"]["merchant_pattern"], "costco gas");
    assert_eq!(upd["similar_matches"]["other_count"], 2);
    assert_eq!(upd["similar_matches"]["uncategorized_count"], 1);

    // Apply to all similar & save rule
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri("/api/v1/transactions/cg-1")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "category_id": fuel_cat_id,
                        "apply_to_similar": true,
                        "create_rule": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let applied = read_json(res).await;
    assert_eq!(applied["similar_applied_count"], 2);

    // Verify all 3 Costco Gas txns are now Fuel, while Costco Whse stayed Groceries!
    let (cg2_cat,): (Option<String>,) =
        sqlx::query_as("SELECT category_id FROM transactions WHERE id = 'cg-2'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let (cg3_cat,): (Option<String>,) =
        sqlx::query_as("SELECT category_id FROM transactions WHERE id = 'cg-3'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let (cw1_cat,): (Option<String>,) =
        sqlx::query_as("SELECT category_id FROM transactions WHERE id = 'cw-1'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(cg2_cat.as_deref(), Some(fuel_cat_id.as_str()));
    assert_eq!(cg3_cat.as_deref(), Some(fuel_cat_id.as_str()));
    assert_eq!(cw1_cat.as_deref(), Some(groc_cat_id.as_str()));

    // Verify deterministic rule was saved for future Costco Gas imports
    let (saved_rule_count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM categorization_rules WHERE match_type = 'contains' AND lower(match_pattern) = 'costco gas' AND set_category_id = ?1",
    )
    .bind(&fuel_cat_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert_eq!(saved_rule_count, 1);
}

#[tokio::test]
async fn test_transactions_summary_and_openai_compatible_ai_assistant_flow() {
    use axum::routing::{get, post};
    use axum::Json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let (app, state, _tmp) = setup_test_app().await;

    // 1. Setup user session
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Sam"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. Seed an account, categories, transactions (including PII in notes), and a W-2 with employee_name
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Chase Sapphire",
                        "institution": "Chase",
                        "account_type": "credit_card",
                        "last_four": "9988",
                        "current_balance_cents": 120000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let acct_id = read_json(res).await["id"].as_str().unwrap().to_string();

    let (groc_cat_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Groceries'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let (dining_cat_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Dining & Coffee'")
            .fetch_one(&state.pool)
            .await
            .unwrap();

    sqlx::query(
        r#"
        INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer, notes)
        VALUES
            ('tx-a', ?1, '2026-10-12', 'Trader Joes', 'TRADER JOES #101 ACCT 9988776655', -14500, ?2, 0, 'SSN 123-45-6789 weekly groceries'),
            ('tx-b', ?1, '2026-11-18', 'Whole Foods', 'WHOLE FOODS MKT', -22000, ?2, 0, 'Holiday groceries'),
            ('tx-c', ?1, '2026-11-22', 'Sweetgreen', 'SWEETGREEN #04', -2450, ?3, 0, 'Lunch')
        "#,
    )
    .bind(&acct_id)
    .bind(&groc_cat_id)
    .bind(&dining_cat_id)
    .execute(&state.pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO w2_forms (id, tax_year, employer, employee_name, box1_wages_cents, box2_fed_tax_cents, box12_401k_trad_cents)
        VALUES ('w2-1', 2025, 'Acme Corp', 'Secret Employee Name', 15000000, 2800000, 2300000)
        "#,
    )
    .execute(&state.pool)
    .await
    .unwrap();

    // 3. Verify GET /api/v1/transactions/summary and min_amount / sort_by filters
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/transactions/summary?category_id={groc_cat_id}&min_amount_cents=10000"
                ))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let summary = read_json(res).await;
    assert_eq!(summary["total"], 2);
    assert_eq!(summary["total_outflow_cents"], 36500);
    assert_eq!(summary["by_month"].as_array().unwrap().len(), 2);
    assert_eq!(summary["by_month"][0]["month"], "2026-10");
    assert_eq!(summary["by_month"][0]["spending_cents"], 14500);
    assert_eq!(summary["by_month"][1]["month"], "2026-11");
    assert_eq!(summary["by_month"][1]["spending_cents"], 22000);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/transactions?sort_by=amount_desc&min_amount_cents=10000")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let sorted = read_json(res).await;
    assert_eq!(sorted["items"][0]["merchant"], "Whole Foods");
    assert_eq!(sorted["items"][1]["merchant"], "Trader Joes");

    // 4. Verify sanitized tool output omits PII (employee_name, raw_description, SSN)
    let tax_out =
        homebudget::services::ai::tools::execute_tool(&state.pool, "get_taxes", &json!({}))
            .await
            .unwrap();
    let tax_str = serde_json::to_string(&tax_out.result).unwrap();
    assert!(!tax_str.contains("Secret Employee Name"));
    assert!(tax_str.contains("150000.0"));

    let tx_out = homebudget::services::ai::tools::execute_tool(
        &state.pool,
        "query_transactions",
        &json!({ "category": "Groceries" }),
    )
    .await
    .unwrap();
    let tx_str = serde_json::to_string(&tx_out.result).unwrap();
    assert!(!tx_str.contains("123-45-6789"));
    assert!(!tx_str.contains("9988776655"));
    assert!(tx_str.contains("[REDACTED-SSN]"));
    assert_eq!(tx_out.result["total_outflow_dollars"], 365.0);

    // 5. Spin up a local mock OpenAI-compatible HTTP server to test full routing
    let captured_tool_results = Arc::new(tokio::sync::Mutex::new(Vec::<Value>::new()));
    let chat_round = Arc::new(AtomicUsize::new(0));
    let cap_clone = captured_tool_results.clone();
    let round_clone = chat_round.clone();

    let mock_router = axum::Router::new()
        .route(
            "/v1/models",
            get(|| async {
                Json(json!({
                    "object": "list",
                    "data": [{ "id": "local-qwen-2.5" }]
                }))
            }),
        )
        .route(
            "/v1/chat/completions",
            post(move |Json(body): Json<Value>| {
                let cap = cap_clone.clone();
                let round_ctr = round_clone.clone();
                async move {
                    // Distinguish structured insights call (no tools) vs assistant tool call
                    if body.get("tools").is_none() {
                        return Json(json!({
                            "model": "local-qwen-2.5",
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": json!({
                                        "headline": "Local OpenAI insights routed cleanly.",
                                        "highlights": ["Groceries totaled $365.00"],
                                        "watchouts": ["Watch Q4 grocery spend"],
                                        "actionable_tips": ["Review monthly budget"]
                                    }).to_string()
                                }
                            }]
                        }));
                    }

                    // Check if tool results are already present in messages
                    let msgs = body["messages"].as_array().cloned().unwrap_or_default();
                    let has_tool_result = msgs.iter().any(|m| m["role"] == "tool");
                    if !has_tool_result {
                        round_ctr.fetch_add(1, Ordering::SeqCst);
                        return Json(json!({
                            "model": "local-qwen-2.5",
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": null,
                                    "tool_calls": [
                                        {
                                            "id": "call_1",
                                            "type": "function",
                                            "function": {
                                                "name": "query_transactions",
                                                "arguments": "{\"category\":\"Groceries\"}"
                                            }
                                        },
                                        {
                                            "id": "call_2",
                                            "type": "function",
                                            "function": {
                                                "name": "navigate_ui",
                                                "arguments": "{\"kind\":\"transactions\",\"label\":\"Groceries Monthly Chart\",\"primary\":true,\"category\":\"Groceries\",\"chart_mode\":\"monthly\"}"
                                            }
                                        }
                                    ]
                                }
                            }]
                        }));
                    }

                    for m in msgs.iter().filter(|m| m["role"] == "tool") {
                        cap.lock().await.push(m.clone());
                    }

                    Json(json!({
                        "model": "local-qwen-2.5",
                        "choices": [{
                            "message": {
                                "role": "assistant",
                                "content": "You spent **$365.00** on Groceries across 2 transactions. I opened the filtered Groceries Monthly chart for you."
                            }
                        }]
                    }))
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mock_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, mock_router).await;
    });

    // 6. Configure HomeBudget to use the local OpenAI-compatible server
    let base_url = format!("http://{addr}/v1");
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ai/config")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "provider": "openai_compatible",
                        "openai_base_url": base_url
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ai_st = read_json(res).await;
    assert_eq!(ai_st["enabled"], true);
    assert_eq!(ai_st["provider"], "openai_compatible");
    assert_eq!(ai_st["analysis_model"], "local-qwen-2.5");
    assert_eq!(ai_st["available_count"], 1);

    // 7. Verify existing /api/v1/ai/insights routes through the OpenAI-compatible layer!
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ai/insights?month=2026-11")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ins = read_json(res).await;
    assert_eq!(ins["model_used"], "local-qwen-2.5");
    assert_eq!(ins["headline"], "Local OpenAI insights routed cleanly.");

    // 8. Verify POST /api/v1/ai/chat executes tool loop, resolves Groceries UUID, and returns primary_action
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ai/chat")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "message": "How much did I spend on Groceries? Chart it by month.",
                        "history": [],
                        "ui_context": { "active_page": "dashboard" }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let chat = read_json(res).await;
    assert_eq!(chat["provider"], "openai_compatible");
    assert_eq!(chat["model_used"], "local-qwen-2.5");
    assert!(chat["answer"].as_str().unwrap().contains("$365.00"));
    assert_eq!(chat["primary_action"]["kind"], "transactions");
    assert_eq!(chat["primary_action"]["category_id"], groc_cat_id);
    assert_eq!(chat["primary_action"]["chart_mode"], "monthly");

    // Verify tool results fed to the model contained zero raw SSNs
    {
        let cap_guard = captured_tool_results.lock().await;
        assert_eq!(cap_guard.len(), 2);
        let combined = serde_json::to_string(&*cap_guard).unwrap();
        assert!(!combined.contains("123-45-6789"));
    }

    // 9. Verify SSE stream endpoint emits status, navigate, and answer frames
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ai/chat/stream")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "message": "Chart my Groceries spending",
                        "history": []
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let sse_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let sse_text = String::from_utf8_lossy(&sse_bytes);
    assert!(sse_text.contains(r#""type":"status""#));
    assert!(sse_text.contains(r#""type":"navigate""#));
    assert!(sse_text.contains(r#""type":"answer""#));

    mock_handle.abort();
}

#[tokio::test]
async fn test_patch_nullable_fields_on_categories_and_bills() {
    let (app, _state, _tmp) = setup_test_app().await;

    // 1. Setup user and capture session cookie
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "nullable_tester",
                        "password": "testpassword123"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. Create category with a budget, omit monthly_budget_cents (should preserve), then clear to null
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/categories")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Hobbies",
                        "kind": "expense",
                        "color": "#6366f1",
                        "monthly_budget_cents": 25_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cat = read_json(res).await;
    let cat_id = cat["id"].as_str().unwrap().to_string();
    assert_eq!(cat["monthly_budget_cents"], 25_000);

    // Omitting monthly_budget_cents preserves existing budget
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/categories/{cat_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "name": "Hobbies & Crafts" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cat = read_json(res).await;
    assert_eq!(cat["name"], "Hobbies & Crafts");
    assert_eq!(cat["monthly_budget_cents"], 25_000);

    // Explicitly passing null clears monthly_budget_cents
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/categories/{cat_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({ "monthly_budget_cents": null }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cat = read_json(res).await;
    assert!(cat["monthly_budget_cents"].is_null());

    // 3. Create account + recurring bill linked to both category and account
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Main Checking",
                        "institution": "Test Bank",
                        "account_type": "checking",
                        "current_balance_cents": 100_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let acct_id = read_json(res).await["id"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/bills")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Fiber Internet",
                        "vendor_pattern": "Fiber",
                        "category_id": cat_id,
                        "account_id": acct_id,
                        "expected_amount_cents": 7_999,
                        "due_day": 15
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bill = read_json(res).await;
    let bill_id = bill["id"].as_str().unwrap().to_string();
    assert_eq!(bill["category_id"], cat_id);
    assert_eq!(bill["account_id"], acct_id);

    // Omitting category_id and account_id preserves both
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/bills/{bill_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "expected_amount_cents": 8_499 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bill = read_json(res).await;
    assert_eq!(bill["expected_amount_cents"], 8_499);
    assert_eq!(bill["category_id"], cat_id);
    assert_eq!(bill["account_id"], acct_id);

    // Explicitly passing null clears category_id and account_id
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/bills/{bill_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({ "category_id": null, "account_id": null }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bill = read_json(res).await;
    assert!(bill["category_id"].is_null());
    assert!(bill["account_id"].is_null());

    // 4. Verify DELETE on nonexistent resource returns 404 Not Found
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/bills/nonexistent-bill-id")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_migration_0004_preserves_document_fks_and_upgrades_cc_rule() {
    use std::str::FromStr;
    use sqlx::migrate::Migrator;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    let tmp = TempDir::new().expect("temp dir");
    let mig_v3_dir = tmp.path().join("migrations_v3");
    std::fs::create_dir_all(&mig_v3_dir).unwrap();
    let src_mig_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    for fname in [
        "0001_initial_schema.sql",
        "0002_taxes_and_mortgages.sql",
        "0003_bill_credit_offsets.sql",
    ] {
        std::fs::copy(src_mig_dir.join(fname), mig_v3_dir.join(fname)).unwrap();
    }

    let config = AppConfig {
        host: "127.0.0.1".into(),
        port: 0,
        data_dir: tmp.path().join("data"),
        frontend_dir: tmp.path().join("no_frontend"),
        cookie_secure: false,
        watch_interval_secs: 60,
        ai_provider: None,
        gemini_api_key: None,
        gemini_model_override: None,
        openai_base_url: None,
        openai_api_key: None,
        openai_model: None,
    };
    std::fs::create_dir_all(&config.data_dir).unwrap();

    // 1. Initialize DB at schema v3 (before migration 0004)
    let db_url = format!("sqlite://{}", config.db_path().display());
    let pre_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::from_str(&db_url)
                .unwrap()
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
    Migrator::new(mig_v3_dir.as_path())
        .await
        .unwrap()
        .run(&pre_pool)
        .await
        .unwrap();

    // Seed account, document, referencing transaction + balance snapshot, and old CC payment rule
    sqlx::query(
        "INSERT INTO accounts (id, name, institution, account_type, account_class, current_balance_cents)
         VALUES ('acct-1', 'Test Checking', 'Test Bank', 'checking', 'asset', 100000)",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, status)
         VALUES ('doc-1', 'stmt.pdf', 'archive/stmt.pdf', 'application/pdf', 1024, 'sha-doc-1', 'statement', 'committed')",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, document_id)
         VALUES ('tx-1', 'acct-1', '2026-11-15', 'Coffee', 'Coffee', -500, 'doc-1')",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, document_id)
         VALUES ('snap-1', 'acct-1', '2026-11-30', 100000, 'statement', 'doc-1')",
    )
    .execute(&pre_pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO categorization_rules (id, name, priority, match_field, match_type, match_pattern, set_is_transfer)
         VALUES ('rule-cc', 'Credit Card Autopay / Payment', 5, 'any', 'regex',
                 '(?i)(autopay|payment[\\s\\-]+thank\\s+you|online\\s*payment|chase\\s*credit\\s*crd|amex\\s*epayment|citi\\s*autopay|capital\\s*one\\s*mobile\\s*pmt)', 1)",
    )
    .execute(&pre_pool)
    .await
    .unwrap();

    // Pre-0004 CHECK constraint must reject 'w2'
    let pre_w2 = sqlx::query(
        "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, status)
         VALUES ('doc-w2-pre', 'w2.pdf', 'archive/w2.pdf', 'application/pdf', 100, 'sha-w2-pre', 'w2', 'staged')",
    )
    .execute(&pre_pool)
    .await;
    assert!(pre_w2.is_err());

    pre_pool.close().await;

    // 2. Run init_db (applies migration 0004 and verifies PRAGMA foreign_key_check)
    let pool = init_db(&config).await.expect("init_db upgrades from v3 to v4");

    // 3. Child FK references must be preserved (NOT set to NULL by DROP TABLE documents)
    let (tx_doc,): (Option<String>,) =
        sqlx::query_as("SELECT document_id FROM transactions WHERE id = 'tx-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tx_doc.as_deref(), Some("doc-1"));

    let (snap_doc,): (Option<String>,) =
        sqlx::query_as("SELECT document_id FROM balance_snapshots WHERE id = 'snap-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(snap_doc.as_deref(), Some("doc-1"));

    // 4. Widened CHECK constraint must accept 'mortgage', 'w2', and 'tax_return'
    for (id, kind) in [("doc-m", "mortgage"), ("doc-w2", "w2"), ("doc-tr", "tax_return")] {
        sqlx::query(
            "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, status)
             VALUES (?1, ?2, ?2, 'application/pdf', 100, ?1, ?3, 'staged')",
        )
        .bind(id)
        .bind(format!("{id}.pdf"))
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap_or_else(|e| panic!("failed to insert document_kind='{kind}': {e}"));
    }

    // 5. Untouched default CC payment rule regex was upgraded
    let (pattern,): (String,) =
        sqlx::query_as("SELECT match_pattern FROM categorization_rules WHERE id = 'rule-cc'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(pattern.contains(r"payment\s+received"));
}

#[tokio::test]
async fn test_document_vault_filter_download_and_mortgage_crud() {
    let (app, state, _tmp) = setup_test_app().await;

    // 1. Setup admin user
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "owner",
                        "password": "supersecurepassword",
                        "display_name": "Home Owner"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. Create a checking account
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Primary Checking",
                        "institution": "Chase",
                        "account_type": "checking",
                        "current_balance_cents": 500000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let acct = read_json(res).await;
    let acct_id = acct["id"].as_str().unwrap().to_string();

    // 3. Ingest a CSV statement and commit its transactions
    let csv_bytes = b"Date,Description,Amount\n2026-11-05,TRADER JOES #123,-84.25\n2026-11-10,PENNYMAC MORTGAGE,-2450.00\n";
    let doc = ingest_file_bytes(
        &state.pool,
        &state.config,
        "chase_nov_2026.csv",
        csv_bytes,
        "upload",
        Some(acct_id.clone()),
    )
    .await
    .expect("ingest csv");

    let payload: Value = serde_json::from_str(doc.staged_payload_json.as_deref().unwrap()).unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/inbox/{}/commit", doc.id))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "account_id": acct_id,
                        "payload": payload,
                        "record_balance_snapshot": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 4. Create a manual mortgage statement via POST /api/v1/mortgages and verify GET
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/mortgages")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "statement_date": "2026-11-01",
                        "due_date": "2026-12-01",
                        "servicer": "Pennymac",
                        "loan_number_last_four": "7890",
                        "unpaid_principal_cents": 34000000,
                        "escrow_balance_cents": 412500,
                        "interest_rate_millipct": 5990,
                        "payment_due_cents": 245000,
                        "principal_due_cents": 52000,
                        "interest_due_cents": 153000,
                        "escrow_due_cents": 40000,
                        "ytd_principal_cents": 560000,
                        "ytd_interest_cents": 1680000,
                        "ytd_escrow_cents": 440000,
                        "notes": "Manual entry test"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let created_mort = read_json(res).await;
    let mort_id = created_mort["id"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/mortgages")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let mort_overview = read_json(res).await;
    assert_eq!(mort_overview["statements"].as_array().unwrap().len(), 1);
    assert_eq!(mort_overview["latest"]["servicer"], "Pennymac");

    // 5. Query Source Documents vault with linked transaction counts and full-text search
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/inbox/vault?search=TRADER%20JOES&status=committed")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let vault = read_json(res).await;
    assert_eq!(vault["total"], 1);
    let item = &vault["items"][0];
    assert_eq!(item["id"], doc.id);
    assert_eq!(item["transaction_count"], 2);
    assert_eq!(item["account_name"], "Primary Checking");
    assert_eq!(vault["summary"]["total_count"], 1);

    // 6. Verify ?download=true serves attachment Content-Disposition vs inline default
    let res_inline = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/inbox/{}/file", doc.id))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_inline.status(), StatusCode::OK);
    assert!(res_inline
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("inline;"));

    let res_dl = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/inbox/{}/file?download=true", doc.id))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_dl.status(), StatusCode::OK);
    assert!(res_dl
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("attachment;"));

    // 7. Verify transactions filter by document_id
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/transactions?document_id={}", doc.id))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let tx_page = read_json(res).await;
    assert_eq!(tx_page["total"], 2);

    // 8. Verify PATCH /api/v1/inbox/{id} can clear and reassign a document's linked account
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/inbox/{}", doc.id))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "account_id": null }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(read_json(res).await["account_id"].is_null());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/inbox/{}", doc.id))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "account_id": acct_id }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(read_json(res).await["account_id"], acct_id);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/inbox/{}", doc.id))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(json!({ "account_id": "nonexistent-acct" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 9. Delete mortgage statement
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/mortgages/{mort_id}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_investments_overview_statements_holdings_sync_and_projections() {
    let (app, state, _tmp) = setup_test_app().await;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Jane Doe"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 1. Create brokerage + 401(k) accounts
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "M1 Individual Brokerage",
                        "institution": "M1 Finance",
                        "account_type": "investment",
                        "current_balance_cents": 1_000_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let brok_id = read_json(res).await["id"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Schwab 401k",
                        "institution": "Charles Schwab",
                        "account_type": "retirement",
                        "current_balance_cents": 1_273_144
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let k401_id = read_json(res).await["id"].as_str().unwrap().to_string();

    // 2. Seed an already-committed Schwab 401k document (mimics pre-existing user archive)
    let schwab_text = "\
YOUR SAVINGS PLAN FOR EMPLOYEES AT ORNL STATEMENT
Period covered: JULY 1, 2026 TO SEPTEMBER 30, 2026
Your Account Value                                        $12,731.44
Change in Plan Account Value
                                                 This Period               This Year
Beginning Value                                 $11,540.27                $8,312.05
Your Contributions                                  715.38                 2,146.14
Employer Contributions                                357.69                1,073.07
Plan Administration and Other                          (6.50)                 (22.50)
Gain/Loss/Net Income                                124.60                1,222.68
Ending Value                                    $12,731.44              $12,731.44
Vested Amount                                   $8,540.19
Schwab Retirement Plan Services, Inc.
\x0c
Asset Allocation and Account Value
STOCKS & STOCK FUNDS                            95%
Large Company                                   75%
ORNL Equity Index Non-Lendable Unit                           736.9000        $13.08              $9,638.65
International / Global                          10%
ORNL MSCI ACWI ex-U.S. Index Non-Le                           100.4200        $13.14                $1,319.52
TOTAL ACCOUNT VALUE                            100%                                               $12,731.44
";
    sqlx::query(
        r#"
        INSERT INTO documents (
            id, original_filename, stored_path, mime_type, file_size_bytes, sha256,
            source, document_kind, parser_used, account_id, status, extracted_text, statement_date
        )
        VALUES ('doc-schwab-q3', 'Schwab 401k - Sep 2026.pdf', '2026/12/schwab.pdf', 'application/pdf', 1024, 'sha-schwab-q3',
            'upload', 'balance_statement', 'Charles Schwab 401(k) Statement Parser', ?1, 'committed', ?2, '2026-09-30')
        "#,
    )
    .bind(&k401_id)
    .bind(schwab_text)
    .execute(&state.pool)
    .await
    .unwrap();

    // 3. First GET /api/v1/investments/overview should auto-backfill committed Schwab statement + holdings!
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/investments/overview")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ov = read_json(res).await;
    assert_eq!(ov["statements"].as_array().unwrap().len(), 1);
    assert_eq!(ov["holdings"].as_array().unwrap().len(), 2);
    assert_eq!(ov["summary"]["ytd_employee_contributions_cents"], 214_614);
    assert_eq!(ov["summary"]["ytd_employer_contributions_cents"], 107_307);
    assert_eq!(ov["summary"]["unvested_cents"], 1_273_144 - 854_019);
    // Detected defaults should pick up monthly 401k & employer match from Schwab statement
    assert_eq!(ov["detected_defaults"]["monthly_401k_employee_cents"], 23_846);
    assert_eq!(ov["detected_defaults"]["monthly_401k_employer_match_cents"], 11_923);

    // 4. Re-running POST /api/v1/investments/sync-documents should be idempotent (still 1 stmt, 2 holdings)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/investments/sync-documents")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let sync_res = read_json(res).await;
    assert_eq!(sync_res["statements_synced"], 1);
    assert_eq!(sync_res["holdings_synced"], 2);

    // 5. Manually create, patch, and verify holding + manual statement
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/investments/holdings")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "account_id": brok_id,
                        "as_of_date": "2026-11-30",
                        "symbol": "VOO",
                        "name": "Vanguard S&P 500 ETF",
                        "quantity": 10.0,
                        "price_cents": 67_000,
                        "market_value_cents": 670_000,
                        "cost_basis_cents": 500_000,
                        "est_annual_income_cents": 8_500
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let holding_id = read_json(res).await["id"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/investments/holdings/{holding_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "market_value_cents": 700_000,
                        "cost_basis_cents": 500_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let patched = read_json(res).await;
    assert_eq!(patched["unrealized_gain_cents"], 200_000);

    // 6. Save retirement projection settings & verify persistence
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/investments/projection-settings")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "current_age": 34,
                        "retirement_age": 62,
                        "annual_salary_cents": 12_000_000,
                        "salary_growth_bps": 300,
                        "expected_return_bps": 800,
                        "inflation_bps": 250,
                        "safe_withdrawal_bps": 400,
                        "employee_401k_mode": "percent",
                        "employee_401k_bps": 600,
                        "employee_401k_monthly_cents": 60_000,
                        "employer_match_mode": "formula",
                        "employer_match_rate_bps": 5000,
                        "employer_match_cap_bps": 600,
                        "employer_base_bps": 200,
                        "employer_match_monthly_cents": 30_000,
                        "ira_monthly_cents": 58_333,
                        "brokerage_monthly_cents": 50_000,
                        "hsa_monthly_cents": 30_000,
                        "extra_monthly_cents": 25_000,
                        "annual_lump_sum_cents": 500_000,
                        "enforce_irs_401k_cap": true,
                        "included_account_ids": [brok_id, k401_id]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/investments/overview")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ov2 = read_json(res).await;
    assert_eq!(ov2["projection_settings"]["current_age"], 34);
    assert_eq!(ov2["projection_settings"]["retirement_age"], 62);
    assert_eq!(ov2["projection_settings"]["extra_monthly_cents"], 25_000);
    assert_eq!(ov2["summary"]["total_unrealized_gain_cents"], 200_000);

    // 7. Verify AI get_investments tool returns sanitized summary without error
    let ai_out =
        homebudget::services::ai::tools::execute_tool(&state.pool, "get_investments", &json!({}))
            .await
            .unwrap();
    assert_eq!(ai_out.result["summary"]["total_portfolio_dollars"], 22731.44);
    assert!(!ai_out.result["top_holdings"].as_array().unwrap().is_empty());

    // 8. Delete holding
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/investments/holdings/{holding_id}"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_recurring_bills_schedules_periods_and_statuses() {
    use chrono::NaiveDate;
    use homebudget::services::analytics::compute_bills_for_month_as_of;

    let (app, state, _tmp) = setup_test_app().await;

    // 1. Setup user session
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Sam"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. Create checking + credit card accounts
    let create_acct = |name: &'static str, kind: &'static str| {
        let app = app.clone();
        let cookie = cookie.clone();
        async move {
            let res = app
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/accounts")
                        .header(header::CONTENT_TYPE, "application/json")
                        .header(header::COOKIE, &cookie)
                        .body(Body::from(
                            json!({
                                "name": name,
                                "institution": "Test Bank",
                                "account_type": kind,
                                "current_balance_cents": 100_000
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            read_json(res).await["id"].as_str().unwrap().to_string()
        }
    };
    let checking_id = create_acct("Checking", "checking").await;
    let card_id = create_acct("Rewards Card", "credit_card").await;

    // 3. Validate bad frequency & bad anchor_date return 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/bills")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Bad Freq",
                        "expected_amount_cents": 1000,
                        "frequency": "every_blue_moon"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/bills")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Bad Anchor",
                        "expected_amount_cents": 1000,
                        "frequency": "annual",
                        "anchor_date": "not-a-date"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 4. Create bills across frequencies
    let create_bill = |payload: Value| {
        let app = app.clone();
        let cookie = cookie.clone();
        async move {
            let res = app
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/api/v1/bills")
                        .header(header::CONTENT_TYPE, "application/json")
                        .header(header::COOKIE, &cookie)
                        .body(Body::from(payload.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            read_json(res).await
        }
    };

    // Annual bill paid Oct 6 (no anchor_date configured -> inferred from real tx)
    let yt_bill = create_bill(json!({
        "name": "YouTube Premium",
        "vendor_pattern": "youtubepremium",
        "account_id": card_id,
        "expected_amount_cents": 16_879,
        "frequency": "annual",
        "due_day": 6
    }))
    .await;
    let yt_id = yt_bill["id"].as_str().unwrap().to_string();

    // Quarterly bill anchored Sep 30 -> next due Dec 30
    create_bill(json!({
        "name": "Trash",
        "vendor_pattern": "5 Star Waste",
        "account_id": card_id,
        "expected_amount_cents": 7_500,
        "frequency": "quarterly",
        "due_day": 30,
        "anchor_date": "2026-09-30"
    }))
    .await;

    // Semi-annual insurance anchored Apr 15 -> due Apr 15 & Oct 15
    create_bill(json!({
        "name": "Auto Insurance",
        "vendor_pattern": "USAA Auto",
        "account_id": checking_id,
        "expected_amount_cents": 60_000,
        "frequency": "semiannual",
        "due_day": 15,
        "anchor_date": "2026-04-15"
    }))
    .await;

    // Monthly bill due 1st that posts early on Nov 30 for Dec
    create_bill(json!({
        "name": "Rent",
        "vendor_pattern": "Maple Apartments",
        "account_id": checking_id,
        "expected_amount_cents": 200_000,
        "frequency": "monthly",
        "due_day": 1
    }))
    .await;

    // Monthly bill with imprecise due_day=15 that posts around day 2
    create_bill(json!({
        "name": "Electric",
        "vendor_pattern": "CUB Electric",
        "account_id": checking_id,
        "expected_amount_cents": 18_200,
        "frequency": "monthly",
        "due_day": 15
    }))
    .await;

    // Monthly bill due 4th (unpaid in Dec when checking data only goes through Nov 30 -> awaiting!)
    let mort_bill = create_bill(json!({
        "name": "Mortgage",
        "vendor_pattern": "PennyMac",
        "account_id": checking_id,
        "expected_amount_cents": 250_000,
        "frequency": "monthly",
        "due_day": 4
    }))
    .await;
    let mort_id = mort_bill["id"].as_str().unwrap().to_string();

    // Biweekly bill anchored Dec 4 -> Dec 4 & Dec 18
    create_bill(json!({
        "name": "Lawn Care",
        "vendor_pattern": "Green Lawn",
        "account_id": card_id,
        "expected_amount_cents": 5_000,
        "frequency": "biweekly",
        "due_day": 4,
        "anchor_date": "2026-12-04"
    }))
    .await;

    // 5. Seed transactions
    let txs: &[(&str, &str, &str, i64)] = &[
        // Card txs (through Dec 5)
        (&card_id, "2025-10-06", "Google *youtubepremium", -13_769),
        (&card_id, "2026-10-06", "Google *youtubepremium", -16_879),
        (&card_id, "2026-09-30", "5 Star Waste", -7_295),
        (&card_id, "2026-12-04", "Green Lawn", -5_000),
        // Checking txs (only imported through Nov 30!)
        (&checking_id, "2026-09-01", "CUB Electric", -18_200),
        (&checking_id, "2026-10-03", "CUB Electric", -18_300),
        (&checking_id, "2026-11-02", "CUB Electric", -18_200),
        (&checking_id, "2026-10-15", "USAA Auto", -60_000),
        (&checking_id, "2026-11-01", "Maple Apartments", -200_000),
        (&checking_id, "2026-11-30", "Maple Apartments", -200_000), // early posting for Dec 1!
        (&checking_id, "2026-10-04", "PennyMac", -250_000), // Nov 4 deliberately unpaid!
    ];
    for (idx, (aid, dt, merch, amt)) in txs.iter().enumerate() {
        sqlx::query(
            "INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, is_transfer)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, 0)",
        )
        .bind(format!("btx-{idx}"))
        .bind(aid)
        .bind(dt)
        .bind(merch)
        .bind(amt)
        .execute(&state.pool)
        .await
        .unwrap();
    }

    // Add a stale manual bill_payments row for YouTube Premium in 2026-12 (simulating old bug workaround):
    // real tx on 2026-10-06 MUST still anchor YouTube Premium to October!
    sqlx::query(
        "INSERT INTO bill_payments (id, bill_id, billing_month, due_date, paid_date, amount_cents, status)
         VALUES ('stale-yt', ?1, '2026-12', '2026-12-06', '2026-12-16', 16000, 'paid')",
    )
    .bind(&yt_id)
    .execute(&state.pool)
    .await
    .unwrap();

    let as_of = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();

    // ── Evaluate December 2026 (as of Dec 16, 2026) ──
    let dec = compute_bills_for_month_as_of(&state.pool, "2026-12", as_of)
        .await
        .unwrap();
    fn find_bill<'a>(
        items: &'a [homebudget::services::analytics::BillStatusItem],
        name: &str,
    ) -> &'a homebudget::services::analytics::BillStatusItem {
        items
            .iter()
            .find(|i| i.bill.name == name)
            .unwrap_or_else(|| panic!("missing bill {name}"))
    }

    // YouTube Premium: annual Oct 6 -> NOT due in Dec, cycle_paid = true, next due 2027-10-06!
    let yt = find_bill(&dec, "YouTube Premium");
    assert_eq!(yt.status, "not_due");
    assert!(!yt.is_due_in_period);
    assert!(yt.cycle_paid);
    assert_eq!(yt.due_date, "2027-10-06");
    assert_eq!(yt.monthly_equivalent_cents, (16_879.0_f64 / 12.0).round() as i64);

    // Trash: quarterly Sep 30 -> DUE Dec 30 -> upcoming (not overdue!)
    let trash = find_bill(&dec, "Trash");
    assert_eq!(trash.status, "upcoming");
    assert!(trash.is_due_in_period);
    assert_eq!(trash.due_date, "2026-12-30");
    assert_eq!(trash.monthly_equivalent_cents, 2_500);

    // Auto Insurance: semiannual Apr 15 & Oct 15 -> NOT due in Dec, paid Oct 15 -> cycle_paid = true!
    let ins = find_bill(&dec, "Auto Insurance");
    assert_eq!(ins.status, "not_due");
    assert!(!ins.is_due_in_period);
    assert!(ins.cycle_paid);
    assert_eq!(ins.due_date, "2027-04-15");
    assert_eq!(ins.monthly_equivalent_cents, 10_000);

    // Rent: due Dec 1, paid early Nov 30 -> PAID (NOT overdue!)
    let rent = find_bill(&dec, "Rent");
    assert_eq!(rent.status, "paid");
    assert_eq!(rent.paid_date.as_deref(), Some("2026-11-30"));

    // Mortgage: due Dec 4, checking statements only through Nov 30 -> AWAITING (NOT overdue!)
    let mort_dec = find_bill(&dec, "Mortgage");
    assert_eq!(mort_dec.status, "awaiting");
    assert_eq!(mort_dec.data_through.as_deref(), Some("2026-11-30"));

    // Lawn Care: biweekly Dec 4 (paid) & Dec 18 (upcoming) -> upcoming for Dec 18, 1/2 paid!
    let lawn = find_bill(&dec, "Lawn Care");
    assert_eq!(lawn.status, "upcoming");
    assert_eq!(lawn.due_date, "2026-12-18");
    assert_eq!(lawn.occurrences_in_period, 2);
    assert_eq!(lawn.paid_occurrences, 1);

    // Electric: due_day=15, posts on 1st–3rd -> due_day_mismatch = true!
    let elec_dec = find_bill(&dec, "Electric");
    assert!(elec_dec.due_day_mismatch);
    assert!(elec_dec.typical_day.unwrap() <= 4);

    // ── Evaluate November 2026 (as of Dec 16, 2026) ──
    let nov = compute_bills_for_month_as_of(&state.pool, "2026-11", as_of)
        .await
        .unwrap();

    // Trash paid Sep 30 -> NOT due in Nov, cycle_paid = true (NOT overdue!)
    let trash_nov = find_bill(&nov, "Trash");
    assert_eq!(trash_nov.status, "not_due");
    assert!(trash_nov.cycle_paid);
    assert_eq!(trash_nov.due_date, "2026-12-30");

    // Mortgage unpaid Nov 4, checking statements imported through Nov 30 -> genuinely OVERDUE!
    let mort_nov = find_bill(&nov, "Mortgage");
    assert_eq!(mort_nov.status, "overdue");

    // Electric in Sep 2026 (due_day=15, paid Sep 1) -> STILL PAID!
    let sep = compute_bills_for_month_as_of(&state.pool, "2026-09", as_of)
        .await
        .unwrap();
    let elec_sep = find_bill(&sep, "Electric");
    assert_eq!(elec_sep.status, "paid");
    assert_eq!(elec_sep.paid_date.as_deref(), Some("2026-09-01"));

    // 6. Test Mark Paid + Undo Mark Paid via HTTP API
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/bills/{mort_id}/pay"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "billing_month": "2026-12",
                        "due_date": "2026-12-04",
                        "amount_cents": 250_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let dec2 = compute_bills_for_month_as_of(&state.pool, "2026-12", as_of)
        .await
        .unwrap();
    let mort_paid = find_bill(&dec2, "Mortgage");
    assert_eq!(mort_paid.status, "paid");
    assert!(mort_paid.manual_payment_id.is_some());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/bills/{mort_id}/pay?month=2026-12"))
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(read_json(res).await["removed"], 1);

    let dec3 = compute_bills_for_month_as_of(&state.pool, "2026-12", as_of)
        .await
        .unwrap();
    assert_eq!(find_bill(&dec3, "Mortgage").status, "awaiting");
}

#[tokio::test]
async fn test_category_budget_suggestions_and_normalization() {
    use homebudget::api::categories::{compute_budget_suggestions_as_of, NormalizeMethod};

    let (app, state, _tmp) = setup_test_app().await;

    // 1. Setup user session
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "sam",
                        "password": "supersecurepassword",
                        "display_name": "Sam"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    // 2. Create checking account and look up Groceries + Dining categories
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/accounts")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "name": "Checking",
                        "institution": "Test",
                        "account_type": "checking",
                        "current_balance_cents": 500_000
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let acct_id = read_json(res).await["id"].as_str().unwrap().to_string();

    let (groc_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Groceries'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let (dining_id,): (String,) =
        sqlx::query_as("SELECT id FROM categories WHERE name = 'Dining & Coffee'")
            .fetch_one(&state.pool)
            .await
            .unwrap();

    // Seed 3 prior completed months (2026-09, 2026-10, 2026-11) + an incomplete Dec month that MUST be excluded
    // Groceries: $600, $620, $1,200 (avg = $806.67, median = $620)
    // Dining: $200, $0, $400 (avg across 3 active months = $200, median = $200)
    // Incomplete Dec: $50 Groceries (should NOT pull down prior-month stats!)
    let txs: &[(&str, &str, i64)] = &[
        ("2026-09-10", &groc_id, -60_000),
        ("2026-09-12", &dining_id, -20_000),
        ("2026-10-10", &groc_id, -62_000),
        ("2026-11-10", &groc_id, -120_000),
        ("2026-11-15", &dining_id, -40_000),
        ("2026-12-02", &groc_id, -5_000),
    ];
    for (idx, (dt, cid, amt)) in txs.iter().enumerate() {
        sqlx::query(
            "INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, category_id, is_transfer)
             VALUES (?1, ?2, ?3, 'Shop', 'Shop', ?4, ?5, 0)",
        )
        .bind(format!("ntx-{idx}"))
        .bind(&acct_id)
        .bind(dt)
        .bind(amt)
        .bind(cid)
        .execute(&state.pool)
        .await
        .unwrap();
    }

    // 3. Deterministic unit check as of 2026-12 (excludes Dec 2026!)
    let avg_res = compute_budget_suggestions_as_of(
        &state.pool,
        "2026-12",
        3,
        NormalizeMethod::Average,
        500,
        0.0,
    )
    .await
    .unwrap();
    assert_eq!(avg_res.months_evaluated, 3);
    assert_eq!(avg_res.window_start_month.as_deref(), Some("2026-09"));
    assert_eq!(avg_res.window_end_month.as_deref(), Some("2026-11"));

    let groc_avg = avg_res
        .suggestions
        .iter()
        .find(|s| s.category_id == groc_id)
        .unwrap();
    assert_eq!(groc_avg.avg_monthly_cents, 80_667);
    assert_eq!(groc_avg.median_monthly_cents, 62_000);
    assert_eq!(groc_avg.suggested_budget_cents, Some(80_500)); // nearest $5

    let dining_avg = avg_res
        .suggestions
        .iter()
        .find(|s| s.category_id == dining_id)
        .unwrap();
    assert_eq!(dining_avg.avg_monthly_cents, 20_000);
    assert_eq!(dining_avg.months_with_spend, 2);
    assert_eq!(dining_avg.suggested_budget_cents, Some(20_000));

    // Median method smooths the $1,200 November spike in Groceries down to $620!
    let med_res = compute_budget_suggestions_as_of(
        &state.pool,
        "2026-12",
        3,
        NormalizeMethod::Median,
        1000,
        0.0,
    )
    .await
    .unwrap();
    let groc_med = med_res
        .suggestions
        .iter()
        .find(|s| s.category_id == groc_id)
        .unwrap();
    assert_eq!(groc_med.suggested_budget_cents, Some(62_000));

    // 4. Test HTTP GET /api/v1/categories/budget-suggestions & POST /api/v1/categories/normalize-budgets
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/categories/budget-suggestions?months=3&method=median&round_to_cents=1000")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let sug_body = read_json(res).await;
    assert_eq!(sug_body["method"], "median");

    // Normalize ONLY Groceries via POST
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/categories/normalize-budgets")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, &cookie)
                .body(Body::from(
                    json!({
                        "category_ids": [groc_id],
                        "months": 3,
                        "method": "median",
                        "round_to_cents": 1000,
                        "buffer_pct": 0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let norm_body = read_json(res).await;
    assert_eq!(norm_body["updated_count"], 1);
    let (new_groc_budget,): (Option<i64>,) =
        sqlx::query_as("SELECT monthly_budget_cents FROM categories WHERE id = ?1")
            .bind(&groc_id)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(new_groc_budget, Some(62_000));
    // Dining should still be unchanged ($450 starter budget)
    let (dining_budget,): (Option<i64>,) =
        sqlx::query_as("SELECT monthly_budget_cents FROM categories WHERE id = ?1")
            .bind(&dining_id)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(dining_budget, Some(45_000));

    // Invalid method returns 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/categories/budget-suggestions?method=bogus")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}
