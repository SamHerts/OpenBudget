//! Integration tests for first-class transfers: automatic matching, manual linking to a
//! ledger row or to a balance-only account, unlinking, link invalidation, and the
//! per-account cash-flow switch.

use axum::http::StatusCode;
use serde_json::json;

use crate::common::{setup_authenticated_app, SeedTx, TestApp};

async fn tx_row(app: &TestApp, account_id: &str, tx_id: &str) -> serde_json::Value {
    let (status, page) = app
        .get_json(&format!(
            "/api/v1/transactions?account_id={account_id}&include_transfers=true&limit=500"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == tx_id)
        .cloned()
        .unwrap_or_else(|| panic!("transaction {tx_id} not listed: {page}"))
}

async fn overview(app: &TestApp) -> serde_json::Value {
    app.get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-12")
        .await
        .1
}

async fn transfer_count(app: &TestApp) -> usize {
    let (status, list) = app.get_json("/api/v1/transfers").await;
    assert_eq!(status, StatusCode::OK);
    list.as_array().unwrap().len()
}

#[tokio::test]
async fn test_auto_match_links_card_payment_pair_once() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let card = app.seed_account("Chase Card", "Chase", "credit_card", 0).await;

    let out = app
        .seed_tx(SeedTx::new(&checking, "2026-11-27", "Chase autopay", -249_694).transfer())
        .await;
    let inn = app
        .seed_tx(SeedTx::new(&card, "2026-11-25", "Automatic Payment", 249_694).transfer())
        .await;
    // Same amount but too far apart, and an unflagged row: neither may match.
    app.seed_tx(SeedTx::new(&card, "2026-10-01", "Automatic Payment", 249_694).transfer())
        .await;
    app.seed_tx(SeedTx::new(&card, "2026-11-26", "Refund", 249_694)).await;

    let (status, summary) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(summary["linked"], 1);

    let (_, list) = app.get_json("/api/v1/transfers").await;
    let t = &list[0];
    assert_eq!(t["kind"], "card_payment");
    assert_eq!(t["from_account_name"], "Checking");
    assert_eq!(t["to_account_name"], "Chase Card");
    assert_eq!(t["amount_cents"], 249_694);
    assert_eq!(t["transfer_date"], "2026-11-27");
    assert_eq!(t["match_source"], "auto");

    let row = tx_row(&app, &checking, &out).await;
    assert_eq!(row["transfer_kind"], "card_payment");
    assert_eq!(row["transfer_counterparty_account_name"], "Chase Card");
    assert_eq!(row["transfer_counterpart_tx_id"], inn.as_str());
    let row = tx_row(&app, &card, &inn).await;
    assert_eq!(row["transfer_counterparty_account_name"], "Checking");
    assert_eq!(row["transfer_counterpart_tx_id"], out.as_str());

    let (_, again) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(again["linked"], 0);
    assert_eq!(transfer_count(&app).await, 1);
}

#[tokio::test]
async fn test_auto_match_prefers_unique_closest_and_skips_ties() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let hysa = app.seed_account("HYSA", "M1", "savings", 0).await;
    let other = app.seed_account("Other Savings", "Ally", "savings", 0).await;

    // Closest of two candidates wins.
    let out = app
        .seed_tx(SeedTx::new(&checking, "2026-10-20", "To HYSA", -700_000).transfer())
        .await;
    let near = app
        .seed_tx(SeedTx::new(&hysa, "2026-10-21", "From bank", 700_000).transfer())
        .await;
    app.seed_tx(SeedTx::new(&other, "2026-10-24", "From bank", 700_000).transfer())
        .await;

    // Two inflows equally close to one outflow: ambiguous, left alone.
    let tie_out = app
        .seed_tx(SeedTx::new(&checking, "2026-09-10", "Transfer", -5_000).transfer())
        .await;
    app.seed_tx(SeedTx::new(&hysa, "2026-09-11", "Transfer", 5_000).transfer())
        .await;
    app.seed_tx(SeedTx::new(&other, "2026-09-09", "Transfer", 5_000).transfer())
        .await;

    let (_, summary) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(summary["linked"], 1, "{summary}");
    assert_eq!(summary["ambiguous"], 1, "{summary}");

    let row = tx_row(&app, &checking, &out).await;
    assert_eq!(row["transfer_counterpart_tx_id"], near.as_str());
    assert_eq!(row["transfer_kind"], "internal");
    let row = tx_row(&app, &checking, &tie_out).await;
    assert!(row["transfer_id"].is_null());

    // The ambiguous outflow can still be linked by hand from its candidates.
    let (status, cands) = app
        .get_json(&format!("/api/v1/transfers/candidates/{tie_out}"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cands.as_array().unwrap().len(), 2);
    assert_eq!(cands[0]["day_distance"], 1);
}

#[tokio::test]
async fn test_unlinked_pair_is_not_rematched_until_linked_by_hand() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let hysa = app.seed_account("HYSA", "M1", "savings", 0).await;
    let out = app
        .seed_tx(SeedTx::new(&checking, "2026-10-20", "To HYSA", -100_000).transfer())
        .await;
    let inn = app
        .seed_tx(SeedTx::new(&hysa, "2026-10-20", "From bank", 100_000).transfer())
        .await;
    app.post_empty("/api/v1/transfers/auto-match").await;
    let (_, list) = app.get_json("/api/v1/transfers").await;
    let id = list[0]["id"].as_str().unwrap().to_string();

    let (status, _) = app.delete_json(&format!("/api/v1/transfers/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    let (_, summary) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(summary["linked"], 0);
    assert_eq!(transfer_count(&app).await, 0);
    // Unlinking keeps both rows out of income and spending.
    assert_eq!(tx_row(&app, &checking, &out).await["is_transfer"], 1);

    let (status, t) = app
        .post_json(
            "/api/v1/transfers",
            json!({ "tx_id": inn, "other_tx_id": out }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["match_source"], "manual");
    assert_eq!(t["from_tx_id"], out.as_str());
    assert_eq!(t["to_tx_id"], inn.as_str());

    // Linking an already-linked row is a conflict.
    let (status, _) = app
        .post_json(
            "/api/v1/transfers",
            json!({ "tx_id": out, "counterparty_account_id": hysa }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn test_link_to_balance_only_account_makes_a_contribution() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let roth = app.seed_account("Roth IRA", "M1", "retirement", 0).await;
    let savings_cat = app.category_id("Groceries").await;
    let out = app
        .seed_tx(
            SeedTx::new(&checking, "2026-12-02", "M1 Finance ACH", -10_000).category(&savings_cat),
        )
        .await;
    app.seed_tx(SeedTx::new(&checking, "2026-12-03", "Paycheck", 500_000)).await;

    let (_, before) = app
        .get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-12")
        .await;
    assert_eq!(before["spending_cents"], 10_000);

    let (status, t) = app
        .post_json(
            "/api/v1/transfers",
            json!({ "tx_id": out, "counterparty_account_id": roth }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["kind"], "contribution");
    assert_eq!(t["from_account_id"], checking.as_str());
    assert_eq!(t["to_account_id"], roth.as_str());
    assert!(t["to_tx_id"].is_null());

    let row = tx_row(&app, &checking, &out).await;
    assert_eq!(row["is_transfer"], 1);
    assert_eq!(row["transfer_counterparty_account_name"], "Roth IRA");
    assert!(row["transfer_counterpart_tx_id"].is_null());

    let (_, after) = app
        .get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-12")
        .await;
    assert_eq!(after["spending_cents"], 0);
    assert_eq!(after["income_cents"], 500_000);

    let (_, by_acct) = app
        .get_json(&format!("/api/v1/transfers?account_id={roth}"))
        .await;
    assert_eq!(by_acct.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn test_link_validation() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let hysa = app.seed_account("HYSA", "M1", "savings", 0).await;
    let a = app.seed_tx(SeedTx::new(&checking, "2026-10-20", "Out", -100).transfer()).await;
    let b = app.seed_tx(SeedTx::new(&hysa, "2026-10-20", "In", 99).transfer()).await;
    let c = app.seed_tx(SeedTx::new(&checking, "2026-10-20", "In", 100).transfer()).await;

    for (body, expected) in [
        (json!({ "tx_id": a, "other_tx_id": b }), StatusCode::BAD_REQUEST),
        (json!({ "tx_id": a, "other_tx_id": c }), StatusCode::BAD_REQUEST),
        (json!({ "tx_id": a, "counterparty_account_id": checking }), StatusCode::BAD_REQUEST),
        (json!({ "tx_id": a }), StatusCode::BAD_REQUEST),
        (json!({ "tx_id": a, "other_tx_id": b, "counterparty_account_id": hysa }), StatusCode::BAD_REQUEST),
        (json!({ "tx_id": "missing", "counterparty_account_id": hysa }), StatusCode::NOT_FOUND),
    ] {
        let (status, resp) = app.post_json("/api/v1/transfers", body.clone()).await;
        assert_eq!(status, expected, "{body} -> {resp}");
    }
    assert_eq!(transfer_count(&app).await, 0);
}

#[tokio::test]
async fn test_editing_a_leg_drops_the_link() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let hysa = app.seed_account("HYSA", "M1", "savings", 0).await;
    for (day, amount) in [("2026-10-01", 1_000), ("2026-10-05", 2_000)] {
        app.seed_tx(SeedTx::new(&checking, day, "Out", -amount).transfer()).await;
        app.seed_tx(SeedTx::new(&hysa, day, "In", amount).transfer()).await;
    }
    let (_, summary) = app.post_empty("/api/v1/transfers/auto-match").await;
    assert_eq!(summary["linked"], 2);
    let (_, list) = app.get_json("/api/v1/transfers").await;
    let leg_a = list[0]["from_tx_id"].as_str().unwrap().to_string();
    let leg_b = list[1]["to_tx_id"].as_str().unwrap().to_string();

    let (status, _) = app
        .patch_json(&format!("/api/v1/transactions/{leg_a}"), json!({ "is_transfer": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(transfer_count(&app).await, 1);

    let (status, _) = app
        .patch_json(&format!("/api/v1/transactions/{leg_b}"), json!({ "amount_cents": 1_234 }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(transfer_count(&app).await, 0);
}

#[tokio::test]
async fn test_investment_account_activity_stays_out_of_cash_flow() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let brokerage = app.seed_account("Brokerage", "M1", "investment", 0).await;
    let (_, acct) = app.get_json(&format!("/api/v1/accounts/{brokerage}")).await;
    assert_eq!(acct["include_in_cash_flow"], 0);
    let (_, acct) = app.get_json(&format!("/api/v1/accounts/{checking}")).await;
    assert_eq!(acct["include_in_cash_flow"], 1);

    app.seed_tx(SeedTx::new(&checking, "2026-12-03", "Paycheck", 500_000)).await;
    app.seed_tx(SeedTx::new(&brokerage, "2026-12-04", "Dividend", 473)).await;

    assert_eq!(overview(&app).await["income_cents"], 500_000);

    let (status, _) = app
        .patch_json(
            &format!("/api/v1/accounts/{brokerage}"),
            json!({ "include_in_cash_flow": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview(&app).await["income_cents"], 500_473);

    // An explicit choice at creation overrides the type default.
    let (status, acct) = app
        .post_json(
            "/api/v1/accounts",
            json!({ "name": "HSA", "account_type": "hsa", "include_in_cash_flow": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(acct["include_in_cash_flow"], 1);
}
