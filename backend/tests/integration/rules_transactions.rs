//! Integration tests for categorization rules, similar-transaction propagation,
//! and historical category budget suggestions & normalization.

use axum::http::StatusCode;
use serde_json::json;

use homebudget::api::categories::{compute_budget_suggestions_as_of, NormalizeMethod};

use crate::common::{setup_authenticated_app, SeedTx};

#[tokio::test]
async fn test_rule_editing_and_similar_transaction_propagation() {
    let app = setup_authenticated_app().await;

    // 1. Edit an existing starter rule (Fuel & Transit) including match_type, match_field, pattern, priority, and clearing set_is_transfer
    let (fuel_rule_id,): (String,) =
        sqlx::query_as("SELECT id FROM categorization_rules WHERE name = 'Fuel & Transit'")
            .fetch_one(app.pool())
            .await
            .unwrap();

    let (status, edited_rule) = app
        .patch_json(
            &format!("/api/v1/rules/{fuel_rule_id}"),
            json!({
                "name": "Fuel & Transit (Updated)",
                "priority": 45,
                "match_field": "any",
                "match_type": "regex",
                "match_pattern": "(?i)(costco\\s*gas|shell\\s*oil|exxon)",
                "set_is_transfer": null,
                "is_active": true
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited_rule["name"], "Fuel & Transit (Updated)");
    assert_eq!(edited_rule["priority"], 45);
    assert_eq!(edited_rule["match_field"], "any");
    assert_eq!(edited_rule["match_type"], "regex");
    assert!(edited_rule["set_is_transfer"].is_null());

    // Invalid regex rejected with 400
    let (status, _) = app
        .patch_json(
            &format!("/api/v1/rules/{fuel_rule_id}"),
            json!({
                "match_type": "regex",
                "match_pattern": "(unclosed"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 2. Test updating one Costco Gas transaction discovers & propagates to other Costco Gas transactions (without touching Costco Whse)
    let acct_id = app
        .seed_account("Visa Card", "UWCU", "credit_card", 50_000)
        .await;
    let fuel_cat_id = app.category_id("Transportation & Fuel").await;
    let groc_cat_id = app.category_id("Groceries").await;

    for (id, dt, merchant, raw_desc, cat_id) in [
        ("cg-1", "2026-11-05", "Costco Gas #2231", "COSTCO GAS #2231 SPRINGFIELD TN", None),
        ("cg-2", "2026-11-19", "Costco Gas #0817", "COSTCO GAS #0817 SHELBYVILLE TN", None),
        (
            "cg-3",
            "2026-12-03",
            "COSTCO GAS #2231 SPRINGFIELD TN",
            "COSTCO GAS #2231 SPRINGFIELD TN",
            Some(groc_cat_id.as_str()),
        ),
        (
            "cw-1",
            "2026-12-04",
            "Costco Whse #2231",
            "COSTCO WHSE #2231 SPRINGFIELD TN",
            Some(groc_cat_id.as_str()),
        ),
    ] {
        app.seed_tx(
            SeedTx::new(&acct_id, dt, merchant, -4500)
                .id(id)
                .raw_description(raw_desc)
                .category_opt(cat_id),
        )
        .await;
    }

    // Update cg-1 -> reports 2 matching sibling Costco Gas transactions (1 uncategorized, 1 in Groceries)
    let (status, upd) = app
        .patch_json(
            "/api/v1/transactions/cg-1",
            json!({ "category_id": fuel_cat_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(upd["category_id"], fuel_cat_id);
    assert_eq!(upd["similar_applied_count"], 0);
    assert_eq!(upd["similar_matches"]["merchant_pattern"], "costco gas");
    assert_eq!(upd["similar_matches"]["other_count"], 2);
    assert_eq!(upd["similar_matches"]["uncategorized_count"], 1);

    // Apply to all similar & save rule
    let (status, applied) = app
        .patch_json(
            "/api/v1/transactions/cg-1",
            json!({
                "category_id": fuel_cat_id,
                "apply_to_similar": true,
                "create_rule": true
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied["similar_applied_count"], 2);

    // Verify all 3 Costco Gas txns are now Fuel, while Costco Whse stayed Groceries!
    let (cg2_cat,): (Option<String>,) =
        sqlx::query_as("SELECT category_id FROM transactions WHERE id = 'cg-2'")
            .fetch_one(app.pool())
            .await
            .unwrap();
    let (cg3_cat,): (Option<String>,) =
        sqlx::query_as("SELECT category_id FROM transactions WHERE id = 'cg-3'")
            .fetch_one(app.pool())
            .await
            .unwrap();
    let (cw1_cat,): (Option<String>,) =
        sqlx::query_as("SELECT category_id FROM transactions WHERE id = 'cw-1'")
            .fetch_one(app.pool())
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
    .fetch_one(app.pool())
    .await
    .unwrap();
    assert_eq!(saved_rule_count, 1);
}

#[tokio::test]
async fn test_category_budget_suggestions_and_normalization() {
    let app = setup_authenticated_app().await;

    // 1. Create checking account and look up Groceries + Dining categories
    let acct_id = app
        .seed_account("Checking", "Test", "checking", 500_000)
        .await;
    let groc_id = app.category_id("Groceries").await;
    let dining_id = app.category_id("Dining & Coffee").await;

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
        let tx_id = format!("ntx-{idx}");
        app.seed_tx(
            SeedTx::new(&acct_id, dt, "Shop", *amt)
                .id(&tx_id)
                .category(cid),
        )
        .await;
    }

    // 2. Deterministic unit check as of 2026-12 (excludes Dec 2026!)
    let avg_res = compute_budget_suggestions_as_of(
        app.pool(),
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
        app.pool(),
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

    // 3. Test HTTP GET /api/v1/categories/budget-suggestions & POST /api/v1/categories/normalize-budgets
    let (status, sug_body) = app
        .get_json("/api/v1/categories/budget-suggestions?months=3&method=median&round_to_cents=1000")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sug_body["method"], "median");

    // Normalize ONLY Groceries via POST
    let (status, norm_body) = app
        .post_json(
            "/api/v1/categories/normalize-budgets",
            json!({
                "category_ids": [groc_id],
                "months": 3,
                "method": "median",
                "round_to_cents": 1000,
                "buffer_pct": 0
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(norm_body["updated_count"], 1);
    let (new_groc_budget,): (Option<i64>,) =
        sqlx::query_as("SELECT monthly_budget_cents FROM categories WHERE id = ?1")
            .bind(&groc_id)
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert_eq!(new_groc_budget, Some(62_000));
    // Dining should still be unchanged ($450 starter budget)
    let (dining_budget,): (Option<i64>,) =
        sqlx::query_as("SELECT monthly_budget_cents FROM categories WHERE id = ?1")
            .bind(&dining_id)
            .fetch_one(app.pool())
            .await
            .unwrap();
    assert_eq!(dining_budget, Some(45_000));

    // Invalid method returns 400
    let (status, _) = app
        .get_json("/api/v1/categories/budget-suggestions?method=bogus")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
