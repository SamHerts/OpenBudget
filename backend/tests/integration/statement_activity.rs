//! Integration tests for backfilling activity rows from committed balance-only statements,
//! and for linking statement deposits to unflagged payments that name the institution.

use axum::http::StatusCode;

use crate::common::{setup_authenticated_app, SeedTx, TestApp};

const ALLY_TEXT: &str = "\
                 Ally Bank Member FDIC
                 Account Number: xxxxxx1234                    Open Date: 01/02/2020
                 Product: Savings Account                      Account Ownership: Single
                 Ending Balance, as of 04/13/2026      $3,512.50

                 Activity
                 Date           Description                         Credits              Debits                Balance
                 03/14/2026     Beginning Balance                                                            $5,000.00
                 03/20/2026     NOW Withdrawal                         $0.00          -$1,000.00             $4,000.00
                                Requested transfer to Pat Example
                 03/25/2026     ACH Withdrawal                         $0.00            -$500.00             $3,500.00
                                Brokerage Cash Deposit
                 04/13/2026     Interest Paid                         $12.50              -$0.00             $3,512.50
                 04/13/2026     Ending Balance                                                               $3,512.50
";

async fn insert_committed_statement(app: &TestApp, id: &str, account_id: &str, text: &str) {
    sqlx::query(
        r#"
        INSERT INTO documents (
            id, original_filename, stored_path, mime_type, file_size_bytes, sha256,
            source, document_kind, parser_used, account_id, status, extracted_text, statement_date
        )
        VALUES (?1, 'Ally Savings - 2026-04.pdf', '2026/04/ally.pdf', 'application/pdf', 1024, ?1,
            'upload', 'balance_statement', 'Deterministic PDF Statement Layout Parser', ?2,
            'committed', ?3, '2026-04-13')
        "#,
    )
    .bind(id)
    .bind(account_id)
    .bind(text)
    .execute(app.pool())
    .await
    .unwrap();
}

async fn account_transactions(app: &TestApp, account_id: &str) -> Vec<serde_json::Value> {
    let (status, page) = app
        .get_json(&format!(
            "/api/v1/transactions?account_id={account_id}&include_transfers=true&limit=500"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page["items"].as_array().unwrap().clone()
}

#[tokio::test]
async fn test_statement_activity_preview_then_import_once() {
    let app = setup_authenticated_app().await;
    let savings = app.seed_account("Ally Savings", "Ally Bank", "savings", 351_250).await;
    let checking = app.seed_account("Checking", "First Test Bank", "checking", 0).await;
    let checking_in = app
        .seed_tx(SeedTx::new(&checking, "2026-03-21", "ACH:ALLY BANK -P2P", 100_000).transfer())
        .await;
    insert_committed_statement(&app, "doc-ally-apr", &savings, ALLY_TEXT).await;

    // Preview: reports what would be added and writes nothing.
    let (status, preview) = app.get_json("/api/v1/inbox/statement-activity").await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["dry_run"], true);
    let docs = preview["documents"].as_array().unwrap();
    assert_eq!(docs.len(), 1, "{preview}");
    assert_eq!(docs[0]["document_id"], "doc-ally-apr");
    assert_eq!(docs[0]["parser_used"], "Ally Bank Statement Parser");
    assert_eq!(docs[0]["found"], 3);
    assert_eq!(docs[0]["new"], 3);
    assert_eq!(docs[0]["new_amount_cents"], -148_750);
    assert_eq!(docs[0]["warnings"].as_array().unwrap().len(), 0);
    assert!(account_transactions(&app, &savings).await.is_empty());

    // Import: rows land in the account, and the withdrawal links to the checking deposit.
    let (status, report) = app.post_empty("/api/v1/inbox/statement-activity").await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["transactions_inserted"], 3);
    assert_eq!(report["transfers_linked"], 1);
    let rows = account_transactions(&app, &savings).await;
    assert_eq!(rows.len(), 3);
    let withdrawal = rows.iter().find(|t| t["amount_cents"] == -100_000).unwrap();
    assert_eq!(withdrawal["transfer_counterpart_tx_id"], checking_in.as_str());
    assert_eq!(withdrawal["transfer_counterparty_account_name"], "Checking");
    let interest = rows.iter().find(|t| t["amount_cents"] == 1_250).unwrap();
    assert_eq!(interest["is_transfer"], 0);

    // The document now carries its rows; its balance and snapshot are untouched.
    let (kind, parser): (String, String) =
        sqlx::query_as("SELECT document_kind, parser_used FROM documents WHERE id = 'doc-ally-apr'")
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert_eq!((kind.as_str(), parser.as_str()), ("statement", "Ally Bank Statement Parser"));
    let (_, accounts) = app.get_json("/api/v1/accounts").await;
    let acct = accounts.as_array().unwrap().iter().find(|a| a["id"] == savings.as_str()).unwrap();
    assert_eq!(acct["current_balance_cents"], 351_250);

    // Running it again finds nothing: the document already has transactions.
    let (_, again) = app.post_empty("/api/v1/inbox/statement-activity").await;
    assert_eq!(again["transactions_inserted"], 0);
    assert!(again["documents"].as_array().unwrap().is_empty(), "{again}");
    assert_eq!(account_transactions(&app, &savings).await.len(), 3);
}

#[tokio::test]
async fn test_statement_activity_skips_rows_already_in_the_account() {
    let app = setup_authenticated_app().await;
    let savings = app.seed_account("Ally Savings", "Ally Bank", "savings", 0).await;
    // The interest row was entered by hand earlier with the same date, amount and text.
    let hash = homebudget::parsers::compute_tx_dedup_hash("2026-04-13", 1_250, "Interest Paid", 0);
    sqlx::query(
        "INSERT INTO transactions (id, account_id, tx_date, merchant, raw_description, amount_cents, dedup_hash)
         VALUES ('tx-manual-interest', ?1, '2026-04-13', 'Interest Paid', 'Interest Paid', 1250, ?2)",
    )
    .bind(&savings)
    .bind(&hash)
    .execute(app.pool())
    .await
    .unwrap();
    insert_committed_statement(&app, "doc-ally-apr", &savings, ALLY_TEXT).await;

    let (_, report) = app.post_empty("/api/v1/inbox/statement-activity").await;
    assert_eq!(report["documents"][0]["found"], 3);
    assert_eq!(report["documents"][0]["new"], 2);
    assert_eq!(report["transactions_inserted"], 2);
    assert_eq!(account_transactions(&app, &savings).await.len(), 3);
}

#[tokio::test]
async fn test_statement_deposit_links_unflagged_payment_naming_institution() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "First Test Bank", "checking", 0).await;
    let ira = app.seed_account("Roth IRA", "M1 Finance", "retirement", 0).await;
    let savings_cat = app.category_id("Savings & Investment").await;

    let payment = app
        .seed_tx(
            SeedTx::new(&checking, "2026-03-05", "Ach:m1 Finance (mofi -ach", -10_000)
                .raw_description("ACH:M1 FINANCE (MOFI -ACH")
                .category(&savings_cat),
        )
        .await;
    // Same amount and date window, but no whole-word "M1": never linked.
    let purchase = app
        .seed_tx(SeedTx::new(&checking, "2026-03-06", "Amazon.com*BC3090QM1", -10_000))
        .await;
    let deposit = app
        .seed_tx(SeedTx::new(&ira, "2026-03-06", "IRA ACH Deposit", 10_000).transfer())
        .await;

    let (status, summary) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(summary["linked"], 1);
    let (_, list) = app.get_json("/api/v1/transfers").await;
    assert_eq!(list[0]["kind"], "contribution");
    assert_eq!(list[0]["from_tx_id"], payment.as_str());
    assert_eq!(list[0]["to_tx_id"], deposit.as_str());

    let rows = account_transactions(&app, &checking).await;
    let row = |id: &str| rows.iter().find(|t| t["id"] == id).unwrap().clone();
    assert_eq!(row(&payment)["is_transfer"], 1, "linking marks the payment as a transfer");
    assert_eq!(row(&purchase)["is_transfer"], 0);

    // Unlinking puts the payment back into spending and is remembered.
    let id = list[0]["id"].as_str().unwrap().to_string();
    let (status, _) = app.delete_json(&format!("/api/v1/transfers/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    let rows = account_transactions(&app, &checking).await;
    assert_eq!(rows.iter().find(|t| t["id"] == payment.as_str()).unwrap()["is_transfer"], 0);
    let ira_rows = account_transactions(&app, &ira).await;
    assert_eq!(ira_rows[0]["is_transfer"], 1, "the statement deposit stays a transfer");
    let (_, again) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(again["linked"], 0);
}

#[tokio::test]
async fn test_manual_link_of_unflagged_leg_is_undone_by_unlink() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "First Test Bank", "checking", 0).await;
    let ira = app.seed_account("Roth IRA", "M1 Finance", "retirement", 0).await;
    let payment = app
        .seed_tx(SeedTx::new(&checking, "2026-03-05", "Brokerage deposit", -10_000))
        .await;

    let (status, t) = app
        .post_json(
            "/api/v1/transfers",
            serde_json::json!({ "tx_id": payment, "counterparty_account_id": ira }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    let rows = account_transactions(&app, &checking).await;
    assert_eq!(rows[0]["is_transfer"], 1);

    let (status, _) = app
        .delete_json(&format!("/api/v1/transfers/{}", t["id"].as_str().unwrap()))
        .await;
    assert_eq!(status, StatusCode::OK);
    let rows = account_transactions(&app, &checking).await;
    assert_eq!(rows[0]["is_transfer"], 0);
}
