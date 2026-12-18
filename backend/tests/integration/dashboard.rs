//! Integration tests for dashboard overview timeframes (1M, 3M, 6M, YTD, All Time,
//! custom ranges), net worth period deltas, and matching transaction drill-down filters.

use axum::http::StatusCode;

use crate::common::{setup_authenticated_app, SeedTx};

#[tokio::test]
async fn test_dashboard_overview_timeframes() {
    let app = setup_authenticated_app().await;

    // Create checking account
    let acct_id = app
        .seed_account("Main Checking", "Chase", "checking", 2_000_000)
        .await;

    // Find Groceries category and set $500/mo budget
    let groceries_id = app.category_id("Groceries").await;
    sqlx::query("UPDATE categories SET monthly_budget_cents = 50000 WHERE id = ?1")
        .bind(&groceries_id)
        .execute(app.pool())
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
        .execute(app.pool())
        .await
        .unwrap();
    }

    // Seed transactions across 2025 & 2026 (plus an internal transfer that must be excluded)
    let tx_rows: &[(&str, &str, i64, Option<&str>, bool)] = &[
        ("2025-06-15", "Payroll", 400_000, None, false),
        ("2025-06-18", "Trader Joe's", -40_000, Some(&groceries_id), false),
        ("2025-11-10", "Payroll", 450_000, None, false),
        ("2025-11-12", "Trader Joe's", -45_000, Some(&groceries_id), false),
        ("2026-02-10", "Payroll", 500_000, None, false),
        ("2026-02-14", "Whole Foods", -50_000, Some(&groceries_id), false),
        ("2026-07-10", "Payroll", 500_000, None, false),
        ("2026-07-15", "Trader Joe's", -60_000, Some(&groceries_id), false),
        ("2026-10-10", "Payroll", 500_000, None, false),
        ("2026-10-12", "Trader Joe's", -50_000, Some(&groceries_id), false),
        ("2026-11-10", "Payroll", 500_000, None, false),
        ("2026-11-15", "Whole Foods", -55_000, Some(&groceries_id), false),
        ("2026-12-10", "Payroll", 600_000, None, false),
        ("2026-12-11", "Trader Joe's", -65_000, Some(&groceries_id), false),
        ("2026-12-12", "Card Payment", -100_000, None, true),
    ];

    for (idx, (dt, merchant, amt, cat_id, is_transfer)) in tx_rows.iter().enumerate() {
        let tx_id = format!("tx-{idx}");
        app.seed_tx(
            SeedTx::new(&acct_id, dt, merchant, *amt)
                .id(&tx_id)
                .category_opt(*cat_id)
                .transfer_if(*is_transfer),
        )
        .await;
    }

    // 1. Default 1M (Dec 2026)
    let (st, m1) = app
        .get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-12")
        .await;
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
    let (st, m3) = app
        .get_json("/api/v1/dashboard/overview?timeframe=3m&month=2026-12")
        .await;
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
    let (st, m6) = app
        .get_json("/api/v1/dashboard/overview?timeframe=6m&month=2026-12")
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(m6["month_count"], 6);
    assert_eq!(m6["active_month_count"], 4);
    assert_eq!(m6["spending_cents"], 230_000);
    assert_eq!(m6["avg_monthly_spending_cents"], 230_000 / 4);
    assert_eq!(m6["monthly_trends"].as_array().unwrap().len(), 6);

    // 4. YTD (Jan–Dec 2026) vs 2025 YTD
    let (st, ytd) = app
        .get_json("/api/v1/dashboard/overview?timeframe=ytd&month=2026-12")
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ytd["timeframe"], "ytd");
    assert_eq!(ytd["income_cents"], 2_600_000);
    assert_eq!(ytd["spending_cents"], 280_000);
    assert_eq!(ytd["prev_month_spending_cents"], 85_000); // 2025 spending
    assert_eq!(ytd["net_worth"]["period_change_cents"], 1_000_000); // $20k - $10k

    // 5. All Time (2025-06 through 2026-12)
    let (st, all) = app
        .get_json("/api/v1/dashboard/overview?timeframe=all&month=2026-12")
        .await;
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
    let (st, cust) = app
        .get_json("/api/v1/dashboard/overview?timeframe=custom&start=2026-10-01&end=2026-11-30")
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cust["timeframe"], "custom");
    assert_eq!(cust["spending_cents"], 105_000);
    assert_eq!(cust["income_cents"], 1_000_000);
    assert_eq!(cust["monthly_trends"].as_array().unwrap().len(), 2);

    // 7. Validation errors return 400
    let (st, _) = app
        .get_json("/api/v1/dashboard/overview?timeframe=bogus")
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = app
        .get_json("/api/v1/dashboard/overview?timeframe=custom&start=2026-12-15&end=2026-12-01")
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 8. Verify Transactions drill-down filters match Overview totals exactly
    // Add an uncategorized expense and an excluded expense in Dec 2026
    app.seed_tx(SeedTx::new(&acct_id, "2026-12-14", "Corner Market", -1234).id("tx-uncat"))
        .await;
    app.seed_tx(
        SeedTx::new(&acct_id, "2026-12-14", "Excluded Charge", -9999)
            .id("tx-excl")
            .category(&groceries_id)
            .excluded(),
    )
    .await;

    // Category + 3M date range + expenses only + exclude excluded/transfers -> matches exact 3M Groceries total
    let (st, tx_cat) = app
        .get_json(&format!(
            "/api/v1/transactions?category_id={groceries_id}&from_date=2026-10-01&to_date=2026-12-31&direction=expense&include_transfers=false&include_excluded=false"
        ))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_cat["total"], 3);
    assert_eq!(tx_cat["total_outflow_cents"], 170_000);
    assert_eq!(tx_cat["total_inflow_cents"], 0);

    // Uncategorized (__uncategorized__) drill-down matches NULL category_id only
    let (st, tx_uncat) = app
        .get_json("/api/v1/transactions?category_id=__uncategorized__&from_date=2026-01-01&to_date=2026-12-31&direction=expense&include_transfers=false&include_excluded=false")
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_uncat["total"], 1);
    assert_eq!(tx_uncat["total_outflow_cents"], 1234);

    // Exact merchant drill-down over 2026 YTD
    let (st, tx_merch) = app
        .get_json("/api/v1/transactions?merchant=Trader%20Joe%27s&from_date=2026-01-01&to_date=2026-12-31&direction=expense&include_transfers=false&include_excluded=false")
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_merch["total"], 3); // Jul, Oct, Dec 2026
    assert_eq!(tx_merch["total_outflow_cents"], 175_000);

    // Income-only drill-down over 3M
    let (st, tx_inc) = app
        .get_json("/api/v1/transactions?from_date=2026-10-01&to_date=2026-12-31&direction=income&include_transfers=false&include_excluded=false")
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_inc["total"], 3);
    assert_eq!(tx_inc["total_inflow_cents"], 1_600_000);
    assert_eq!(tx_inc["total_outflow_cents"], 0);

    // Invalid direction returns 400
    let (st, _) = app.get_json("/api/v1/transactions?direction=sideways").await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

/// Merchant refunds in a real expense category reduce that category's spending instead of
/// counting as income; uncategorized inflows stay income because they may be genuine.
#[tokio::test]
async fn test_overview_nets_refunds_against_spending() {
    let app = setup_authenticated_app().await;
    let acct_id = app
        .seed_account("Rewards Card", "Chase", "credit_card", 0)
        .await;
    let shopping = app.category_id("Shopping").await;
    let salary = app.category_id("Income / Salary").await;
    let uncategorized = app.category_id("Uncategorized").await;

    for tx in [
        SeedTx::new(&acct_id, "2026-11-03", "PAYROLL", 500_000).category(&salary),
        SeedTx::new(&acct_id, "2026-11-05", "AMAZON", -50_000).category(&shopping),
        SeedTx::new(&acct_id, "2026-11-12", "AMAZON RETURN", 20_000).category(&shopping),
        SeedTx::new(&acct_id, "2026-11-20", "IRS TREAS TAX REF", 10_000).category(&uncategorized),
        SeedTx::new(&acct_id, "2026-11-21", "UNKNOWN DEPOSIT", 5_000),
    ] {
        app.seed_tx(tx).await;
    }

    let (status, ov) = app
        .get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-11")
        .await;
    assert_eq!(status, StatusCode::OK);
    // Salary + uncategorized inflows; the Shopping refund is not income.
    assert_eq!(ov["income_cents"], 515_000);
    // $500 purchase minus $200 refund.
    assert_eq!(ov["spending_cents"], 30_000);
    assert_eq!(ov["net_savings_cents"], 485_000);

    let cats = ov["spending_by_category"].as_array().unwrap();
    assert_eq!(cats.len(), 1);
    assert_eq!(cats[0]["category_name"], "Shopping");
    assert_eq!(cats[0]["spent_cents"], 30_000);

    let merchants = ov["top_merchants"].as_array().unwrap();
    assert_eq!(merchants.len(), 1, "refund-only merchants are not top spenders");
    assert_eq!(merchants[0]["merchant"], "AMAZON");

    let trend = ov["monthly_trends"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["month"] == "2026-11")
        .expect("Nov trend point");
    assert_eq!(trend["income_cents"], 515_000);
    assert_eq!(trend["spending_cents"], 30_000);

    // Transactions summary charts follow the same rule; raw Inflow/Outflow stay sign-based.
    let (status, summary) = app
        .get_json("/api/v1/transactions/summary?month=2026-11")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary["total_inflow_cents"], 535_000);
    assert_eq!(summary["total_outflow_cents"], 50_000);
    assert_eq!(summary["by_month"][0]["income_cents"], 515_000);
    assert_eq!(summary["by_month"][0]["spending_cents"], 30_000);

    // The in-memory regex-search path uses the same rule.
    let (status, summary) = app
        .get_json("/api/v1/transactions/summary?month=2026-11&search=AMAZON&search_regex=true")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary["total_inflow_cents"], 20_000);
    assert_eq!(summary["by_month"][0]["income_cents"], 0);
    assert_eq!(summary["by_month"][0]["spending_cents"], 30_000);
}
