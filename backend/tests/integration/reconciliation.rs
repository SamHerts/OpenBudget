//! Integration tests for balance reconciliation (account detail, unexplained-drop warnings),
//! investment returns net of transfers, and the `borrowing` transfer kind.

use axum::http::StatusCode;
use serde_json::json;

use crate::common::{setup_authenticated_app, SeedTx, TestApp};

/// Replaces the account's creation snapshot with the given (date, balance) history.
async fn set_history(app: &TestApp, account_id: &str, points: &[(&str, i64)]) {
    sqlx::query("DELETE FROM balance_snapshots WHERE account_id = ?1")
        .bind(account_id)
        .execute(app.pool())
        .await
        .unwrap();
    for (date, balance) in points {
        let (status, body) = app
            .post_json(
                &format!("/api/v1/accounts/{account_id}/snapshots"),
                json!({ "snapshot_date": date, "balance_cents": balance }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

async fn detail(app: &TestApp, account_id: &str) -> serde_json::Value {
    let (status, body) = app.get_json(&format!("/api/v1/accounts/{account_id}/detail")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[tokio::test]
async fn test_unexplained_drop_is_flagged_until_the_withdrawal_is_recorded() {
    let app = setup_authenticated_app().await;
    let savings = app.seed_account("HYSA", "Test Bank", "savings", 0).await;
    let checking = app.seed_account("Checking", "Other Bank", "checking", 0).await;
    set_history(&app, &savings, &[("2026-01-31", 500_000), ("2026-02-28", 300_500), ("2026-03-31", 301_000)]).await;
    app.seed_tx(SeedTx::new(&savings, "2026-02-28", "Interest Paid", 500)).await;
    app.seed_tx(SeedTx::new(&savings, "2026-03-31", "Interest Paid", 500)).await;

    let d = detail(&app, &savings).await;
    assert_eq!(d["is_investment"], false);
    assert_eq!(d["transaction_count"], 2);
    assert_eq!(d["snapshots"].as_array().unwrap().len(), 3);
    let periods = d["periods"].as_array().unwrap();
    assert_eq!(periods.len(), 2);
    // Newest first: March is fully explained by interest.
    assert_eq!(periods[0]["end_date"], "2026-03-31");
    assert_eq!(periods[0]["unexplained_cents"], 0);
    assert!(periods[0]["warning"].is_null());
    // February fell $2,000 more than the $5 of interest explains.
    assert_eq!(periods[1]["change_cents"], -199_500);
    assert_eq!(periods[1]["other_activity_cents"], 500);
    assert_eq!(periods[1]["unexplained_cents"], -200_000);
    assert!(periods[1]["warning"].as_str().unwrap().contains("withdrawal"));
    let (_, warnings) = app.get_json("/api/v1/accounts/balance-warnings").await;
    assert_eq!(warnings.as_array().unwrap().len(), 1, "{warnings}");
    assert_eq!(warnings[0]["account_name"], "HYSA");

    // Recording the withdrawal as a transfer to checking (no ledger row here) explains it.
    let deposit = app
        .seed_tx(SeedTx::new(&checking, "2026-02-10", "From HYSA", 200_000).transfer())
        .await;
    let (status, t) = app
        .post_json("/api/v1/transfers", json!({ "tx_id": deposit, "counterparty_account_id": savings }))
        .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    let d = detail(&app, &savings).await;
    let feb = &d["periods"][1];
    assert_eq!(feb["transfers_out_cents"], 200_000);
    assert_eq!(feb["unexplained_cents"], 0);
    assert!(feb["warning"].is_null());
    assert_eq!(d["transfers"].as_array().unwrap().len(), 1);
    assert_eq!(d["total_transfers_out_cents"], 200_000);
    let (_, warnings) = app.get_json("/api/v1/accounts/balance-warnings").await;
    assert!(warnings.as_array().unwrap().is_empty(), "{warnings}");
}

#[tokio::test]
async fn test_card_debt_reconciles_in_balance_terms() {
    let app = setup_authenticated_app().await;
    let card = app.seed_account("Card", "Test Bank", "credit_card", 0).await;
    set_history(&app, &card, &[("2026-01-25", 10_000), ("2026-02-25", 25_000)]).await;
    app.seed_tx(SeedTx::new(&card, "2026-02-03", "Groceries", -20_000)).await;
    app.seed_tx(SeedTx::new(&card, "2026-02-20", "Payment", 10_000).transfer()).await;

    let p = &detail(&app, &card).await["periods"][0];
    assert_eq!(p["change_cents"], 15_000, "owed $150 more");
    assert_eq!(p["other_activity_cents"], 20_000, "charges raise what is owed");
    assert_eq!(p["transfers_in_cents"], 10_000);
    // $150 more owed = $200 charges - $100 payment + $50 unexplained (missing charges).
    assert_eq!(p["unexplained_cents"], 5_000);
    assert!(p["warning"].as_str().unwrap().contains("charges"));
}

#[tokio::test]
async fn test_investment_returns_exclude_contributions() {
    let app = setup_authenticated_app().await;
    let ira = app.seed_account("Roth IRA", "M1 Finance", "retirement", 0).await;
    let brokerage = app.seed_account("Brokerage", "Broker", "investment", 0).await;
    set_history(&app, &ira, &[("2025-01-01", 1_000_000), ("2026-01-01", 1_210_000)]).await;
    set_history(&app, &brokerage, &[("2025-01-01", 500_000), ("2026-01-01", 450_000)]).await;
    // $1,000 deposited halfway through the year: $1,100 of the $2,100 rise is growth.
    app.seed_tx(SeedTx::new(&ira, "2025-07-02", "IRA ACH Deposit", 100_000).transfer()).await;

    let (status, report) = app.get_json("/api/v1/investments/returns?range=all").await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let accounts = report["accounts"].as_array().unwrap();
    let ira_row = accounts.iter().find(|a| a["account_name"] == "Roth IRA").unwrap();
    assert_eq!(ira_row["flow_source"], "ledger");
    assert_eq!(ira_row["contributions_cents"], 100_000);
    assert_eq!(ira_row["growth_cents"], 110_000);
    // Modified Dietz: about half a year of the deposit counts as invested capital.
    let pct = ira_row["return_pct"].as_f64().unwrap();
    assert!((pct - 110_000.0 / 1_050_000.0 * 100.0).abs() < 0.05, "{pct}");
    let b = accounts.iter().find(|a| a["account_name"] == "Brokerage").unwrap();
    assert_eq!(b["flow_source"], "none");
    assert_eq!(b["growth_cents"], -50_000);
    assert_eq!(report["total"]["growth_cents"], 60_000);
    assert_eq!(report["total"]["contributions_cents"], 100_000);

    let (status, _) = app.get_json("/api/v1/investments/returns?range=5y").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_margin_loan_draw_is_a_borrowing_transfer() {
    let app = setup_authenticated_app().await;
    let brokerage = app.seed_account("Brokerage", "M1 Finance", "investment", 0).await;
    let cash = app.seed_account("Cash Account", "M1 Finance", "savings", 0).await;
    app.seed_tx(
        SeedTx::new(&brokerage, "2026-11-02", "M1 Internal cash transfer", -200_000).transfer(),
    )
    .await;
    app.seed_tx(SeedTx::new(&cash, "2026-11-02", "Instant transfer from M1 Borrow", 200_000).transfer())
        .await;

    let (_, summary) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(summary["linked"], 1);
    let (_, list) = app.get_json("/api/v1/transfers").await;
    assert_eq!(list[0]["kind"], "borrowing");

    let id = list[0]["id"].as_str().unwrap();
    let (status, t) = app
        .patch_json(&format!("/api/v1/transfers/{id}"), json!({ "kind": "withdrawal" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["kind"], "withdrawal");
    let (status, _) = app
        .patch_json(&format!("/api/v1/transfers/{id}"), json!({ "kind": "gift" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = app
        .patch_json("/api/v1/transfers/nope", json!({ "kind": "internal" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
