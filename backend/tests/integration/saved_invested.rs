//! Integration tests for the Saved/Invested figure: contributions, savings-category rows,
//! mortgage principal split out of the payment, withdrawals (and their tax flags), and the
//! monthly target.

use axum::http::StatusCode;
use serde_json::json;

use crate::common::{setup_authenticated_app, SeedTx, TestApp};

const MONTH: &str = "/api/v1/dashboard/overview?timeframe=month&month=2026-12";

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

async fn create_statement(app: &TestApp, mortgage: &str) -> String {
    let (status, stmt) = app
        .post_json(
            "/api/v1/mortgages",
            json!({
                "account_id": mortgage,
                "statement_date": "2026-11-06",
                "due_date": "2026-12-01",
                "servicer": "Pennymac",
                "unpaid_principal_cents": 30_304_755,
                "escrow_balance_cents": 0,
                "interest_rate_millipct": 6_000,
                "payment_due_cents": 218_342,
                "principal_due_cents": 40_218,
                "interest_due_cents": 151_266,
                "escrow_due_cents": 26_858,
                "ytd_principal_cents": 460_000,
                "ytd_interest_cents": 2_090_000,
                "ytd_escrow_cents": 322_296
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stmt}");
    stmt["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn test_saved_invested_splits_mortgage_principal_and_nets_withdrawals() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let mortgage = app.seed_account("Mortgage", "Pennymac", "mortgage", 0).await;
    let roth = app.seed_account("Roth IRA", "M1", "retirement", 0).await;
    let housing = app.category_id("Housing & Rent").await;
    let savings = app.category_id("Savings & Investment").await;

    app.seed_tx(SeedTx::new(&checking, "2026-12-01", "Paycheck", 500_000)).await;
    let payment = app
        .seed_tx(SeedTx::new(&checking, "2026-12-04", "Ach:pennymac -cash", -218_342).category(&housing))
        .await;
    // Not linked to any account yet: counts through its savings-kind category.
    app.seed_tx(SeedTx::new(&checking, "2026-12-06", "M1 Finance ACH", -10_000).category(&savings))
        .await;
    let contribution = app
        .seed_tx(SeedTx::new(&checking, "2026-12-10", "Roth ACH", -20_000).category(&housing))
        .await;
    let distribution = app
        .seed_tx(SeedTx::new(&checking, "2026-12-15", "IRA distribution", 30_000))
        .await;

    // Before the statement exists, the whole payment is spending.
    let (_, before) = app.get_json(MONTH).await;
    assert_eq!(before["spending_cents"], 218_342 + 20_000);
    assert_eq!(before["saved_invested"]["savings_category_cents"], 10_000);
    assert_eq!(before["saved_invested"]["mortgage_principal_cents"], 0);

    let stmt_id = create_statement(&app, &mortgage).await;

    for (tx, counterparty) in [(&contribution, &roth), (&distribution, &roth)] {
        let (status, t) = app
            .post_json(
                "/api/v1/transfers",
                json!({ "tx_id": tx, "counterparty_account_id": counterparty }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{t}");
    }

    let (status, o) = app.get_json(MONTH).await;
    assert_eq!(status, StatusCode::OK, "{o}");
    // The distribution is a withdrawal, not income; only interest and escrow are spending.
    assert_eq!(o["income_cents"], 500_000);
    assert_eq!(o["spending_cents"], 218_342 - 40_218);
    let s = &o["saved_invested"];
    assert_eq!(s["contributions_cents"], 20_000);
    assert_eq!(s["savings_category_cents"], 10_000);
    assert_eq!(s["mortgage_principal_cents"], 40_218);
    assert_eq!(s["withdrawals_cents"], 30_000);
    assert_eq!(s["total_cents"], 20_000 + 10_000 + 40_218 - 30_000);
    assert!((s["rate_pct"].as_f64().unwrap() - 8.4122).abs() < 0.001, "{s}");
    let flags = s["retirement_withdrawals"].as_array().unwrap();
    assert_eq!(flags.len(), 1, "{s}");
    assert_eq!(flags[0]["tax_form"], "1099-R");
    assert_eq!(flags[0]["from_account_name"], "Roth IRA");
    assert_eq!(flags[0]["amount_cents"], 30_000);

    let housing_row = o["spending_by_category"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["category_name"] == "Housing & Rent")
        .cloned()
        .unwrap();
    assert_eq!(housing_row["spent_cents"], 218_342 - 40_218);
    let trend = o["monthly_trends"].as_array().unwrap().last().cloned().unwrap();
    assert_eq!(trend["month"], "2026-12");
    assert_eq!(trend["saved_invested_cents"], 40_218);

    let row = tx_row(&app, &checking, &payment).await;
    assert_eq!(row["mortgage_principal_cents"], 40_218);
    assert_eq!(row["mortgage_interest_cents"], 151_266);
    assert_eq!(row["mortgage_escrow_cents"], 26_858);

    let (_, taxes) = app.get_json("/api/v1/taxes/overview").await;
    assert_eq!(taxes["retirement_withdrawals"].as_array().unwrap().len(), 1, "{taxes}");

    // Moving the payment out of the statement's window drops the split...
    let (status, _) = app
        .patch_json(&format!("/api/v1/transactions/{payment}"), json!({ "tx_date": "2026-12-28" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, o) = app.get_json(MONTH).await;
    assert_eq!(o["spending_cents"], 218_342);
    assert_eq!(o["saved_invested"]["mortgage_principal_cents"], 0);
    // ...and moving it back restores it.
    app.patch_json(&format!("/api/v1/transactions/{payment}"), json!({ "tx_date": "2026-12-03" }))
        .await;
    let (_, o) = app.get_json(MONTH).await;
    assert_eq!(o["saved_invested"]["mortgage_principal_cents"], 40_218);

    // Deleting the statement leaves the payment whole again.
    let (status, _) = app.delete_json(&format!("/api/v1/mortgages/{stmt_id}")).await;
    assert_eq!(status, StatusCode::OK);
    let row = tx_row(&app, &checking, &payment).await;
    assert!(row["mortgage_principal_cents"].is_null(), "{row}");
}

#[tokio::test]
async fn test_savings_target_scales_with_the_period() {
    let app = setup_authenticated_app().await;

    let (status, t) = app.get_json("/api/v1/dashboard/savings-target").await;
    assert_eq!(status, StatusCode::OK);
    assert!(t["monthly_target_cents"].is_null());

    let (status, t) = app
        .put_json("/api/v1/dashboard/savings-target", json!({ "monthly_target_cents": 150_000 }))
        .await;
    assert_eq!(status, StatusCode::OK, "{t}");
    assert_eq!(t["monthly_target_cents"], 150_000);

    let (_, o) = app.get_json(MONTH).await;
    assert_eq!(o["saved_invested"]["monthly_target_cents"], 150_000);
    assert_eq!(o["saved_invested"]["target_cents"], 150_000);
    let (_, o) = app
        .get_json("/api/v1/dashboard/overview?timeframe=custom&start=2026-10-01&end=2026-12-31")
        .await;
    assert_eq!(o["saved_invested"]["target_cents"], 450_000, "{}", o["saved_invested"]);

    let (status, _) = app
        .put_json("/api/v1/dashboard/savings-target", json!({ "monthly_target_cents": -1 }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, t) = app
        .put_json("/api/v1/dashboard/savings-target", json!({ "monthly_target_cents": null }))
        .await;
    assert!(t["monthly_target_cents"].is_null());
    let (_, o) = app.get_json(MONTH).await;
    assert!(o["saved_invested"]["target_cents"].is_null());
}

#[tokio::test]
async fn test_payroll_401k_and_employer_match_count_as_saved() {
    let app = setup_authenticated_app().await;
    let checking = app.seed_account("Checking", "UWCU", "checking", 0).await;
    let k401 = app.seed_account("Schwab 401k", "Schwab", "retirement", 0).await;
    app.seed_tx(SeedTx::new(&checking, "2026-02-25", "Net pay", 700_000)).await;

    sqlx::query(
        "INSERT INTO paystubs (id, pay_date, employer, gross_pay_cents, net_pay_cents, retirement_401k_cents)
         VALUES ('ps-feb', '2026-02-25', 'Employer', 815_512, 700_000, 23_846)",
    )
    .execute(app.pool())
    .await
    .unwrap();
    // Q1 match of $357.69 reported on the quarterly statement.
    sqlx::query(
        "INSERT INTO investment_statements (id, account_id, statement_date, period_start,
             employee_contributions_cents, employer_contributions_cents)
         VALUES ('st-q1', ?1, '2026-03-31', '2026-01-01', 71_538, 35_769)",
    )
    .bind(&k401)
    .execute(app.pool())
    .await
    .unwrap();

    let (_, o) = app
        .get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-02")
        .await;
    let s = &o["saved_invested"];
    assert_eq!(s["payroll_retirement_cents"], 23_846, "{s}");
    // February's 28 of the quarter's 90 days.
    assert_eq!(s["employer_match_cents"], 13_188, "{s}");
    assert_eq!(s["total_cents"], 23_846 + 13_188);
    assert_eq!(s["rate_base_cents"], 700_000 + 23_846 + 13_188);
    // Income itself stays the cash that arrived.
    assert_eq!(o["income_cents"], 700_000);

    let (_, q) = app
        .get_json("/api/v1/dashboard/overview?timeframe=custom&start=2026-01-01&end=2026-03-31")
        .await;
    assert_eq!(q["saved_invested"]["employer_match_cents"], 35_769);
}
