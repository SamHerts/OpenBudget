//! Integration tests for the monthly Budgets view: budget vs. actual, unbudgeted and
//! uncategorized spending, rollover carry, and rollover feeding the Overview budgets.

use axum::http::StatusCode;
use chrono::NaiveDate;
use homebudget::services::budgets::compute_budget_month;
use serde_json::json;

use crate::common::{setup_authenticated_app, SeedTx};

#[tokio::test]
async fn test_budget_month_with_rollover() {
    let app = setup_authenticated_app().await;
    let acct = app.seed_account("Checking", "Chase", "checking", 1_000_000).await;
    let groceries = app.category_id("Groceries").await;
    let dining = app.category_id("Travel").await;

    // Groceries $500/mo with rollover from October; Travel has no budget.
    let (status, body) = app
        .patch_json(
            &format!("/api/v1/categories/{groceries}"),
            json!({
                "monthly_budget_cents": 50_000,
                "rollover_enabled": true,
                "rollover_start_month": "2026-10",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    for (date, merchant, cents, cat) in [
        ("2026-09-10", "Trader Joe's", -90_000, Some(groceries.as_str())), // before rollover start
        ("2026-10-10", "Trader Joe's", -30_000, Some(groceries.as_str())), // +200 carry
        ("2026-11-10", "Trader Joe's", -60_000, Some(groceries.as_str())), // -100 → carry 100
        ("2026-12-05", "Trader Joe's", -40_000, Some(groceries.as_str())),
        ("2026-12-06", "Trader Joe's", 5_000, Some(groceries.as_str())), // refund nets
        ("2026-12-07", "Delta", -8_000, Some(dining.as_str())),
        ("2026-12-08", "Mystery", -2_500, None),
        ("2026-12-01", "Payroll", 400_000, None),
    ] {
        app.seed_tx(SeedTx::new(&acct, date, merchant, cents).category_opt(cat)).await;
    }

    let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
    let res = compute_budget_month(app.pool(), "2026-12", today).await.unwrap();
    assert!(res.is_current_month);
    assert_eq!((res.days_elapsed, res.days_in_month), (19, 31));
    assert_eq!(res.history_months.len(), 12);
    assert_eq!(res.history_months.last().unwrap(), "2026-12");

    let g = res.categories.iter().find(|c| c.category_id == groceries).unwrap();
    assert_eq!(g.rollover_in_cents, 10_000);
    assert_eq!(g.available_cents, Some(60_000));
    assert_eq!(g.spent_cents, 35_000);
    assert_eq!(g.remaining_cents, Some(25_000));
    assert_eq!(&g.history_cents[8..], &[90_000, 30_000, 60_000, 35_000]);

    let d = res.categories.iter().find(|c| c.category_id == dining).unwrap();
    assert_eq!(d.available_cents, None);
    assert_eq!(res.unbudgeted_spent_cents, 8_000);
    assert_eq!(res.uncategorized_spent_cents, 2_500);
    assert_eq!(res.total_spent_cents, 45_500);
    assert_eq!(res.budgeted_spent_cents, 35_000);
    assert_eq!(res.total_rollover_cents, 10_000);
    assert_eq!(res.income_cents, 400_000);
    assert!(res.categories.iter().all(|c| c.category_name != "Uncategorized"));

    // Past and future months.
    let past = compute_budget_month(app.pool(), "2026-11", today).await.unwrap();
    assert_eq!(past.days_elapsed, 30);
    let future = compute_budget_month(app.pool(), "2027-01", today).await.unwrap();
    assert!(future.is_future_month);
    assert_eq!(future.days_elapsed, 0);

    // HTTP endpoint and validation.
    let (status, body) = app.get_json("/api/v1/budgets/month?month=2026-12").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["month"], "2026-12");
    let (status, _) = app.get_json("/api/v1/budgets/month?month=2026-13").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The single-month Overview includes the rollover in the category budget.
    let (status, ov) = app
        .get_json("/api/v1/dashboard/overview?timeframe=month&month=2026-12")
        .await;
    assert_eq!(status, StatusCode::OK, "{ov}");
    let row = ov["spending_by_category"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["category_id"] == groceries.as_str())
        .unwrap();
    assert_eq!(row["budget_cents"], 60_000);
    assert_eq!(row["monthly_budget_cents"], 50_000);
    assert_eq!(row["rollover_cents"], 10_000);
}

#[tokio::test]
async fn test_enabling_rollover_defaults_start_to_current_month() {
    let app = setup_authenticated_app().await;
    let groceries = app.category_id("Groceries").await;
    let (status, body) = app
        .patch_json(
            &format!("/api/v1/categories/{groceries}"),
            json!({ "monthly_budget_cents": 50_000, "rollover_enabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["rollover_start_month"], homebudget::date_util::current_ym());
}
