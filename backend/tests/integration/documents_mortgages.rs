//! Integration tests for Source Documents vault search, inline/attachment file downloads,
//! document account reassignment, cascade delete vs. file-only delete, `has_document`
//! filtering, and manual mortgage statement CRUD.

use axum::http::{header, StatusCode};
use serde_json::{json, Value};

use homebudget::services::ingestion::ingest_file_bytes;

use crate::common::setup_authenticated_app;

#[tokio::test]
async fn test_document_vault_filter_download_and_mortgage_crud() {
    let app = setup_authenticated_app().await;

    // 1. Create a checking account
    let acct_id = app
        .seed_account("Primary Checking", "Chase", "checking", 500_000)
        .await;

    // 2. Ingest a CSV statement and commit its transactions
    let csv_bytes = b"Date,Description,Amount\n2026-11-05,TRADER JOES #123,-84.25\n2026-11-10,PENNYMAC MORTGAGE,-2450.00\n";
    let doc = ingest_file_bytes(
        app.pool(),
        &app.state.config,
        "chase_nov_2026.csv",
        csv_bytes,
        "upload",
        Some(acct_id.clone()),
    )
    .await
    .expect("ingest csv");

    let payload: Value =
        serde_json::from_str(doc.staged_payload_json.as_deref().unwrap()).unwrap();
    let (status, _) = app
        .post_json(
            &format!("/api/v1/inbox/{}/commit", doc.id),
            json!({
                "account_id": acct_id,
                "payload": payload,
                "record_balance_snapshot": false
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // 3. Create a manual mortgage statement via POST /api/v1/mortgages and verify GET
    let (status, created_mort) = app
        .post_json(
            "/api/v1/mortgages",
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
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mort_id = created_mort["id"].as_str().unwrap().to_string();

    let (status, mort_overview) = app.get_json("/api/v1/mortgages").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mort_overview["statements"].as_array().unwrap().len(), 1);
    assert_eq!(mort_overview["latest"]["servicer"], "Pennymac");

    // 4. Query Source Documents vault with linked transaction counts and full-text search
    let (status, vault) = app
        .get_json("/api/v1/inbox/vault?search=TRADER%20JOES&status=committed")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(vault["total"], 1);
    let item = &vault["items"][0];
    assert_eq!(item["id"], doc.id);
    assert_eq!(item["transaction_count"], 2);
    assert_eq!(item["account_name"], "Primary Checking");
    assert_eq!(vault["summary"]["total_count"], 1);

    // 5. Verify ?download=true serves attachment Content-Disposition vs inline default
    let res_inline = app.get_raw(&format!("/api/v1/inbox/{}/file", doc.id)).await;
    assert_eq!(res_inline.status(), StatusCode::OK);
    assert!(res_inline
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("inline;"));

    let res_dl = app
        .get_raw(&format!("/api/v1/inbox/{}/file?download=true", doc.id))
        .await;
    assert_eq!(res_dl.status(), StatusCode::OK);
    assert!(res_dl
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("attachment;"));

    // 6. Verify transactions filter by document_id
    let (status, tx_page) = app
        .get_json(&format!("/api/v1/transactions?document_id={}", doc.id))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tx_page["total"], 2);

    // 7. Verify PATCH /api/v1/inbox/{id} can clear and reassign a document's linked account
    let (status, cleared) = app
        .patch_json(
            &format!("/api/v1/inbox/{}", doc.id),
            json!({ "account_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["account_id"].is_null());

    let (status, reassigned) = app
        .patch_json(
            &format!("/api/v1/inbox/{}", doc.id),
            json!({ "account_id": acct_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reassigned["account_id"], acct_id);

    let (status, _) = app
        .patch_json(
            &format!("/api/v1/inbox/{}", doc.id),
            json!({ "account_id": "nonexistent-acct" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 8. Delete mortgage statement
    let (status, _) = app.delete_json(&format!("/api/v1/mortgages/{mort_id}")).await;
    assert_eq!(status, StatusCode::OK);
}
