//! End-to-end authentication setup (real Argon2 hashing), ledger CSV ingestion,
//! watched-folder scanning, and Home Assistant Bearer API token authentication.

use axum::http::StatusCode;
use serde_json::{json, Value};

use homebudget::services::ingestion::ingest_file_bytes;
use homebudget::watcher::scan_inbox_once;

use crate::common::{setup_app, setup_authenticated_app};

#[tokio::test]
async fn test_full_auth_ledger_ingestion_and_ha_flow() {
    let mut app = setup_app().await;

    // 1. Health check (public)
    let (status, _) = app.get_json("/api/v1/health").await;
    assert_eq!(status, StatusCode::OK);

    // 2. Auth status -> needs_setup = true
    let (_, body) = app.get_json("/api/v1/auth/status").await;
    assert_eq!(body["needs_setup"], true);

    // 3. Initial admin setup -> exercises real Argon2 password hashing & Set-Cookie
    let res = app
        .post_raw(
            "/api/v1/auth/setup",
            json!({
                "username": "sam",
                "password": "supersecurepassword",
                "display_name": "Jane Doe"
            }),
        )
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    app.set_cookie_from_response(&res);

    // 4. Create credit card account
    let (status, cc_acct) = app
        .post_json(
            "/api/v1/accounts",
            json!({
                "name": "Chase Sapphire",
                "institution": "Chase",
                "account_type": "credit_card",
                "last_four": "4821",
                "current_balance_cents": 150000
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let cc_id = cc_acct["id"].as_str().unwrap().to_string();
    assert_eq!(cc_acct["account_class"], "liability");

    // 5. Ingest a Chase CSV deterministically into staging queue
    let csv_bytes = b"Transaction Date,Post Date,Description,Category,Type,Amount\n2026-12-02,2026-12-03,TRADER JOE'S #123,Groceries,Sale,-94.25\n2026-12-05,2026-12-06,PAYMENT THANK YOU - WEB,,Payment,1000.00\n";
    let doc = ingest_file_bytes(
        app.pool(),
        &app.state.config,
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
    let (status, commit_body) = app
        .post_json(
            &format!("/api/v1/inbox/{}/commit", doc.id),
            json!({
                "account_id": cc_id,
                "payload": staged_payload,
                "record_balance_snapshot": true
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(commit_body["transactions_inserted"], 2);

    // 7. Verify Monthly Overview excludes credit card payment transfer from spending
    let (status, ov) = app.get_json("/api/v1/dashboard/overview?month=2026-12").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ov["spending_cents"], 9425);
    assert_eq!(ov["income_cents"], 0); // Payment transfer excluded!

    // 8. Test watched inbox folder scanner with a paystub .txt drop
    let paystub_txt = "ACME CORP\nEARNINGS STATEMENT\nPay Date: 12/15/2026\nGross Pay $5,000.00\nFederal Income Tax $800.00\n401(k) Pre-Tax $500.00\nNet Pay $3,200.00\n";
    std::fs::write(
        app.state.config.inbox_dir().join("paystub_dec.txt"),
        paystub_txt,
    )
    .unwrap();
    let ingested = scan_inbox_once(app.pool(), &app.state.config)
        .await
        .unwrap();
    assert_eq!(ingested, 1);

    // 9. Create API token & hit Home Assistant integration endpoint using Bearer auth
    let (status, tok_body) = app
        .post_json("/api/v1/auth/tokens", json!({ "name": "Home Assistant Pi" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let raw_token = tok_body["raw_token"].as_str().unwrap();

    let (status, ha_body) = app
        .get_bearer_json("/api/v1/integrations/home-assistant/summary", raw_token)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ha_body["pending_inbox_documents"], 1);
    assert_eq!(ha_body["total_liabilities_dollars"], 1500.0);
}

/// Snapshot dates are validated on write, and a malformed date already stored (e.g. from
/// before validation existed) no longer panics the Net Worth views.
#[tokio::test]
async fn test_snapshot_dates_validated_and_malformed_rows_do_not_panic() {
    let app = setup_authenticated_app().await;
    let acct_id = app
        .seed_account("Savings", "Ally", "savings", 100_000)
        .await;

    for bad in ["123456é", "2026-02-30", "11/05/2026"] {
        let (status, _) = app
            .post_json(
                &format!("/api/v1/accounts/{acct_id}/snapshots"),
                json!({ "snapshot_date": bad, "balance_cents": 1 }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        let (status, _) = app
            .post_json(
                "/api/v1/accounts/check-in",
                json!({ "snapshot_date": bad, "entries": [] }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "check-in {bad}");
    }

    let (status, _) = app
        .post_json(
            &format!("/api/v1/accounts/{acct_id}/snapshots"),
            json!({ "snapshot_date": "2026-11-30", "balance_cents": 120_000 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Legacy malformed row written directly; byte 7 splits the multibyte char.
    sqlx::query(
        "INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, notes)
         VALUES ('legacy-bad', ?1, '123456é', 5, 'manual', '')",
    )
    .bind(&acct_id)
    .execute(app.pool())
    .await
    .unwrap();

    let (status, _) = app.get_json("/api/v1/dashboard/net-worth").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = app
        .get_json("/api/v1/dashboard/overview?timeframe=all&month=2026-11")
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = app.get_json("/api/v1/investments/overview").await;
    assert_eq!(status, StatusCode::OK);
}

/// Editing an account while echoing its stored balance back (as the Edit Account form does)
/// must not record a "manual" snapshot dated today, or later-imported, older-dated statements
/// (e.g. a statement showing the account was emptied) can never update the current balance.
#[tokio::test]
async fn test_account_edit_with_unchanged_balance_does_not_snapshot() {
    let app = setup_authenticated_app().await;
    let acct_id = app
        .seed_account("Old HYSA", "Ally", "savings", 954_135)
        .await;
    // Leave the account as a statement import does: its only balance is the statement's.
    sqlx::query("DELETE FROM balance_snapshots WHERE account_id = ?1")
        .bind(&acct_id)
        .execute(app.pool())
        .await
        .unwrap();
    let (status, _) = app
        .post_json(
            &format!("/api/v1/accounts/{acct_id}/snapshots"),
            json!({ "snapshot_date": "2026-08-13", "balance_cents": 954_135 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Rename only, with the stored balance echoed back.
    let (status, body) = app
        .patch_json(
            &format!("/api/v1/accounts/{acct_id}"),
            json!({ "name": "Ally HYSA (closed)", "current_balance_cents": 954_135 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["balance_updated_at"], "2026-08-13");

    let (_, snaps) = app
        .get_json(&format!("/api/v1/accounts/{acct_id}/snapshots"))
        .await;
    assert_eq!(snaps.as_array().unwrap().len(), 1, "no manual snapshot added");

    // A newer statement still moves the current balance.
    let (status, _) = app
        .post_json(
            &format!("/api/v1/accounts/{acct_id}/snapshots"),
            json!({ "snapshot_date": "2026-11-13", "balance_cents": 204 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, acct) = app.get_json(&format!("/api/v1/accounts/{acct_id}")).await;
    assert_eq!(acct["current_balance_cents"], 204);

    // A real balance change is still recorded as a manual snapshot.
    let (status, body) = app
        .patch_json(
            &format!("/api/v1/accounts/{acct_id}"),
            json!({ "current_balance_cents": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["current_balance_cents"], 0);
    let (_, snaps) = app
        .get_json(&format!("/api/v1/accounts/{acct_id}/snapshots"))
        .await;
    let snaps = snaps.as_array().unwrap();
    assert_eq!(snaps.len(), 3);
    assert_eq!(snaps[0]["source"], "manual");
    assert_eq!(snaps[0]["balance_cents"], 0);
}
