//! Integration tests for Source Documents vault search, inline/attachment file downloads,
//! document account reassignment, cascade delete vs. file-only delete, `has_document`
//! filtering, and manual mortgage statement CRUD.

use axum::http::{header, StatusCode};
use serde_json::{json, Value};

use homebudget::services::ingestion::ingest_file_bytes;

use crate::common::{setup_authenticated_app, SeedTx};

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

#[tokio::test]
async fn test_document_delete_cascade_option_and_missing_document_filter() {
    let app = setup_authenticated_app().await;

    // 1. Create checking account
    let acct_id = app
        .seed_account("Checking", "Test Bank", "checking", 200_000)
        .await;

    // 2. Seed two committed documents, linked transactions, linked balance snapshots, and one manual tx
    sqlx::query(
        "INSERT INTO documents (id, original_filename, stored_path, mime_type, file_size_bytes, sha256, document_kind, account_id, status)
         VALUES ('doc-keep', 'jan.pdf', 'jan.pdf', 'application/pdf', 100, 'sha-keep', 'statement', ?1, 'committed'),
                ('doc-cascade', 'feb.pdf', 'feb.pdf', 'application/pdf', 100, 'sha-cascade', 'statement', ?1, 'committed')",
    )
    .bind(&acct_id)
    .execute(app.pool())
    .await
    .unwrap();

    app.seed_tx(
        SeedTx::new(&acct_id, "2026-01-15", "Grocery Store", -5000)
            .id("tx-keep-1")
            .raw_description("GROCERY")
            .document("doc-keep"),
    )
    .await;
    app.seed_tx(
        SeedTx::new(&acct_id, "2026-02-10", "Coffee Shop", -650)
            .id("tx-casc-1")
            .raw_description("COFFEE")
            .document("doc-cascade"),
    )
    .await;
    app.seed_tx(
        SeedTx::new(&acct_id, "2026-02-12", "Gas Station", -4200)
            .id("tx-casc-2")
            .raw_description("GAS")
            .document("doc-cascade"),
    )
    .await;
    app.seed_tx(
        SeedTx::new(&acct_id, "2026-02-14", "Cash Haircut", -3000)
            .id("tx-manual")
            .raw_description("HAIRCUT"),
    )
    .await;

    sqlx::query("DELETE FROM balance_snapshots WHERE account_id = ?1")
        .bind(&acct_id)
        .execute(app.pool())
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, document_id)
         VALUES ('snap-jan', ?1, '2026-01-31', 150000, 'document', 'doc-keep'),
                ('snap-feb', ?1, '2026-02-28', 200000, 'document', 'doc-cascade')",
    )
    .bind(&acct_id)
    .execute(app.pool())
    .await
    .unwrap();

    // 3. Verify missing_document_count and has_document filters before any deletions
    let (status, page_all) = app.get_json("/api/v1/transactions").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page_all["total"], 4);
    assert_eq!(page_all["missing_document_count"], 1);

    let (_, page_no_doc) = app
        .get_json("/api/v1/transactions?has_document=false")
        .await;
    assert_eq!(page_no_doc["total"], 1);
    assert_eq!(page_no_doc["items"][0]["id"], "tx-manual");

    let (_, page_has_doc) = app.get_json("/api/v1/transactions?has_document=true").await;
    assert_eq!(page_has_doc["total"], 3);
    assert_eq!(page_has_doc["missing_document_count"], 0);

    // 4. Delete doc-cascade WITH delete_records=true -> deletes its 2 txs + 1 snapshot and resyncs balance to snap-jan ($1,500)
    let (status, del_casc) = app
        .delete_json("/api/v1/inbox/doc-cascade?delete_records=true")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(del_casc["ok"], true);
    assert_eq!(del_casc["deleted_records"]["transactions"], 2);
    assert_eq!(del_casc["deleted_records"]["balance_snapshots"], 1);
    assert_eq!(del_casc["deleted_records"]["total"], 3);

    let (bal_after_casc,): (i64,) =
        sqlx::query_as("SELECT current_balance_cents FROM accounts WHERE id = ?1")
            .bind(&acct_id)
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert_eq!(bal_after_casc, 150_000);

    // 5. Delete doc-keep WITHOUT delete_records -> file removed, tx-keep-1 stays with document_id=NULL -> now 2 without doc!
    let (status, del_keep) = app.delete_json("/api/v1/inbox/doc-keep").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(del_keep["deleted_records"]["total"], 0);

    let (_, page_final) = app.get_json("/api/v1/transactions").await;
    assert_eq!(page_final["total"], 2);
    assert_eq!(page_final["missing_document_count"], 2);
}

/// Two concurrent commits of the same staged document (e.g. a double-click) must
/// result in exactly one success and one `409 Conflict`, with no duplicated
/// non-transaction records (mortgage statements, paystubs, W-2s, ...).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_concurrent_commit_of_same_document_is_rejected_once() {
    let app = std::sync::Arc::new(setup_authenticated_app().await);
    let acct_id = app
        .seed_account("Mortgage", "Pennymac", "mortgage", -34_000_000)
        .await;

    let csv_bytes = b"Date,Description,Amount\n2026-11-10,PENNYMAC MORTGAGE,-2450.00\n";
    let doc = ingest_file_bytes(
        app.pool(),
        &app.state.config,
        "pennymac_nov_2026.csv",
        csv_bytes,
        "upload",
        Some(acct_id.clone()),
    )
    .await
    .expect("ingest csv");

    let mut payload: Value =
        serde_json::from_str(doc.staged_payload_json.as_deref().unwrap()).unwrap();
    payload["mortgage"] = json!({
        "statement_date": "2026-11-01",
        "due_date": "2026-12-01",
        "servicer": "Pennymac",
        "loan_number_last_four": "7890",
        "unpaid_principal_cents": 34000000,
        "escrow_balance_cents": 412500,
        "interest_rate_millipct": 5990,
        "payment_due_cents": 245000,
        "principal_due_cents": 70000,
        "interest_due_cents": 135000,
        "escrow_due_cents": 40000,
        "ytd_principal_cents": 0,
        "ytd_interest_cents": 0,
        "ytd_escrow_cents": 0,
        "matched_bill_id": null
    });
    let body = json!({
        "account_id": acct_id,
        "payload": payload,
        "record_balance_snapshot": false
    });
    let uri = format!("/api/v1/inbox/{}/commit", doc.id);

    const ATTEMPTS: usize = 4;
    let handles: Vec<_> = (0..ATTEMPTS)
        .map(|_| {
            let app = app.clone();
            let uri = uri.clone();
            let body = body.clone();
            tokio::spawn(async move { app.post_json(&uri, body).await.0 })
        })
        .collect();
    let mut ok = 0;
    for h in handles {
        let status = h.await.unwrap();
        match status {
            StatusCode::OK => ok += 1,
            StatusCode::CONFLICT => {}
            other => panic!("unexpected status {other}"),
        }
    }
    assert_eq!(ok, 1, "exactly one concurrent commit should succeed");

    let mortgages: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM mortgage_statements WHERE document_id = ?1")
            .bind(&doc.id)
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert_eq!(mortgages, 1);

    let txs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM transactions WHERE document_id = ?1")
        .bind(&doc.id)
        .fetch_one(app.pool())
        .await
        .unwrap();
    assert_eq!(txs, 1);
}

/// Reimport re-parses before deleting anything: a successful reimport replaces the
/// committed rows (without flagging the new staged rows as duplicates of the old ones),
/// and a failed re-parse leaves the committed records and status untouched.
#[tokio::test]
async fn test_reimport_is_atomic_and_does_not_self_flag_duplicates() {
    let app = setup_authenticated_app().await;
    let acct_id = app
        .seed_account("Primary Checking", "Chase", "checking", 500_000)
        .await;

    let csv_bytes = b"Date,Description,Amount\n2026-11-05,TRADER JOES #123,-84.25\n2026-11-10,SHELL OIL,-40.00\n";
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
            json!({ "account_id": acct_id, "payload": payload, "record_balance_snapshot": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let tx_count = |pool: sqlx::SqlitePool, id: String| async move {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM transactions WHERE document_id = ?1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    // 1. Failed re-parse: replace the archived file with a directory so reading it fails.
    let archived = app.state.config.archive_dir().join(&doc.stored_path);
    let backup = archived.with_extension("bak");
    std::fs::rename(&archived, &backup).unwrap();
    std::fs::create_dir(&archived).unwrap();
    let (status, _) = app
        .post_empty(&format!("/api/v1/inbox/{}/reimport", doc.id))
        .await;
    assert!(status.is_server_error() || status.is_client_error(), "got {status}");
    assert_eq!(tx_count(app.pool().clone(), doc.id.clone()).await, 2, "records must survive");
    let doc_status: String = sqlx::query_scalar("SELECT status FROM documents WHERE id = ?1")
        .bind(&doc.id)
        .fetch_one(app.pool())
        .await
        .unwrap();
    assert_eq!(doc_status, "committed");

    // 2. Successful reimport: rows removed, re-staged rows are not self-duplicates.
    std::fs::remove_dir(&archived).unwrap();
    std::fs::rename(&backup, &archived).unwrap();
    let (status, body) = app
        .post_empty(&format!("/api/v1/inbox/{}/reimport", doc.id))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(tx_count(app.pool().clone(), doc.id.clone()).await, 0);
    assert_eq!(body["document"]["status"], "staged");
    let staged: Value =
        serde_json::from_str(body["document"]["staged_payload_json"].as_str().unwrap()).unwrap();
    let txs = staged["transactions"].as_array().unwrap();
    assert_eq!(txs.len(), 2);
    for tx in txs {
        assert_eq!(tx["is_duplicate"], false, "{tx}");
        assert_eq!(tx["include"], true, "{tx}");
    }
}
