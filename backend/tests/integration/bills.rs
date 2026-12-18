//! Integration tests for recurring bills: nullable PATCH semantics, multi-cadence
//! billing periods & status evaluation, manual mark-paid / undo, regex auto-generation,
//! pattern preview (including hidden-transfer surfacing), and discovery deduplication.

use axum::http::StatusCode;
use chrono::NaiveDate;
use serde_json::{json, Value};

use homebudget::services::analytics::{compute_bills_for_month_as_of, BillStatusItem};

use crate::common::{setup_authenticated_app, SeedTx};

fn find_bill<'a>(items: &'a [BillStatusItem], name: &str) -> &'a BillStatusItem {
    items
        .iter()
        .find(|i| i.bill.name == name)
        .unwrap_or_else(|| panic!("missing bill {name}"))
}

#[tokio::test]
async fn test_patch_nullable_fields_on_categories_and_bills() {
    let app = setup_authenticated_app().await;

    // 1. Create category with a budget, omit monthly_budget_cents (should preserve), then clear to null
    let (status, cat) = app
        .post_json(
            "/api/v1/categories",
            json!({
                "name": "Hobbies",
                "kind": "expense",
                "color": "#6366f1",
                "monthly_budget_cents": 25_000
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let cat_id = cat["id"].as_str().unwrap().to_string();
    assert_eq!(cat["monthly_budget_cents"], 25_000);

    // Omitting monthly_budget_cents preserves existing budget
    let (status, cat) = app
        .patch_json(
            &format!("/api/v1/categories/{cat_id}"),
            json!({ "name": "Hobbies & Crafts" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cat["name"], "Hobbies & Crafts");
    assert_eq!(cat["monthly_budget_cents"], 25_000);

    // Explicitly passing null clears monthly_budget_cents
    let (status, cat) = app
        .patch_json(
            &format!("/api/v1/categories/{cat_id}"),
            json!({ "monthly_budget_cents": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(cat["monthly_budget_cents"].is_null());

    // 2. Create account + recurring bill linked to both category and account
    let acct_id = app
        .seed_account("Main Checking", "Test Bank", "checking", 100_000)
        .await;

    let (status, bill) = app
        .post_json(
            "/api/v1/bills",
            json!({
                "name": "Fiber Internet",
                "vendor_pattern": "Fiber",
                "category_id": cat_id,
                "account_id": acct_id,
                "expected_amount_cents": 7_999,
                "due_day": 15
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let bill_id = bill["id"].as_str().unwrap().to_string();
    assert_eq!(bill["category_id"], cat_id);
    assert_eq!(bill["account_id"], acct_id);

    // Omitting category_id and account_id preserves both
    let (status, bill) = app
        .patch_json(
            &format!("/api/v1/bills/{bill_id}"),
            json!({ "expected_amount_cents": 8_499 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bill["expected_amount_cents"], 8_499);
    assert_eq!(bill["category_id"], cat_id);
    assert_eq!(bill["account_id"], acct_id);

    // Explicitly passing null clears category_id and account_id
    let (status, bill) = app
        .patch_json(
            &format!("/api/v1/bills/{bill_id}"),
            json!({ "category_id": null, "account_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(bill["category_id"].is_null());
    assert!(bill["account_id"].is_null());

    // 3. Verify DELETE on nonexistent resource returns 404 Not Found
    let (status, _) = app.delete_json("/api/v1/bills/nonexistent-bill-id").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_recurring_bills_schedules_periods_and_statuses() {
    let app = setup_authenticated_app().await;

    // 1. Create checking + credit card accounts
    let checking_id = app
        .seed_account("Checking", "Test Bank", "checking", 100_000)
        .await;
    let card_id = app
        .seed_account("Rewards Card", "Test Bank", "credit_card", 100_000)
        .await;

    // 2. Validate bad frequency & bad anchor_date return 400
    let (status, _) = app
        .post_json(
            "/api/v1/bills",
            json!({
                "name": "Bad Freq",
                "expected_amount_cents": 1000,
                "frequency": "every_blue_moon"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = app
        .post_json(
            "/api/v1/bills",
            json!({
                "name": "Bad Anchor",
                "expected_amount_cents": 1000,
                "frequency": "annual",
                "anchor_date": "not-a-date"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 3. Create bills across frequencies
    let create_bill = |payload: Value| {
        let app = &app;
        async move {
            let (status, body) = app.post_json("/api/v1/bills", payload).await;
            assert_eq!(status, StatusCode::OK);
            body
        }
    };

    // Annual bill paid Oct 6 (no anchor_date configured -> inferred from real tx)
    let yt_bill = create_bill(json!({
        "name": "YouTube Premium",
        "vendor_pattern": "youtubepremium",
        "account_id": card_id,
        "expected_amount_cents": 16_879,
        "frequency": "annual",
        "due_day": 6
    }))
    .await;
    let yt_id = yt_bill["id"].as_str().unwrap().to_string();

    // Quarterly bill anchored Sep 30 -> next due Dec 30
    create_bill(json!({
        "name": "Trash",
        "vendor_pattern": "5 Star Waste",
        "account_id": card_id,
        "expected_amount_cents": 7_500,
        "frequency": "quarterly",
        "due_day": 30,
        "anchor_date": "2026-09-30"
    }))
    .await;

    // Semi-annual insurance anchored Apr 15 -> due Apr 15 & Oct 15
    create_bill(json!({
        "name": "Auto Insurance",
        "vendor_pattern": "USAA Auto",
        "account_id": checking_id,
        "expected_amount_cents": 60_000,
        "frequency": "semiannual",
        "due_day": 15,
        "anchor_date": "2026-04-15"
    }))
    .await;

    // Monthly bill due 1st that posts early on Nov 30 for Dec
    create_bill(json!({
        "name": "Rent",
        "vendor_pattern": "Maple Apartments",
        "account_id": checking_id,
        "expected_amount_cents": 200_000,
        "frequency": "monthly",
        "due_day": 1
    }))
    .await;

    // Monthly bill with imprecise due_day=15 that posts around day 2
    create_bill(json!({
        "name": "Electric",
        "vendor_pattern": "CUB Electric",
        "account_id": checking_id,
        "expected_amount_cents": 18_200,
        "frequency": "monthly",
        "due_day": 15
    }))
    .await;

    // Monthly bill due 4th (unpaid in Dec when checking data only goes through Nov 30 -> awaiting!)
    let mort_bill = create_bill(json!({
        "name": "Mortgage",
        "vendor_pattern": "PennyMac",
        "account_id": checking_id,
        "expected_amount_cents": 250_000,
        "frequency": "monthly",
        "due_day": 4
    }))
    .await;
    let mort_id = mort_bill["id"].as_str().unwrap().to_string();

    // Biweekly bill anchored Dec 4 -> Dec 4 & Dec 18
    create_bill(json!({
        "name": "Lawn Care",
        "vendor_pattern": "Green Lawn",
        "account_id": card_id,
        "expected_amount_cents": 5_000,
        "frequency": "biweekly",
        "due_day": 4,
        "anchor_date": "2026-12-04"
    }))
    .await;

    // 4. Seed transactions
    let txs: &[(&str, &str, &str, i64)] = &[
        // Card txs (through Dec 5)
        (&card_id, "2025-10-06", "Google *youtubepremium", -13_769),
        (&card_id, "2026-10-06", "Google *youtubepremium", -16_879),
        (&card_id, "2026-09-30", "5 Star Waste", -7_295),
        (&card_id, "2026-12-04", "Green Lawn", -5_000),
        // Checking txs (only imported through Nov 30!)
        (&checking_id, "2026-09-01", "CUB Electric", -18_200),
        (&checking_id, "2026-10-03", "CUB Electric", -18_300),
        (&checking_id, "2026-11-02", "CUB Electric", -18_200),
        (&checking_id, "2026-10-15", "USAA Auto", -60_000),
        (&checking_id, "2026-11-01", "Maple Apartments", -200_000),
        (&checking_id, "2026-11-30", "Maple Apartments", -200_000), // early posting for Dec 1!
        (&checking_id, "2026-10-04", "PennyMac", -250_000), // Nov 4 deliberately unpaid!
    ];
    for (idx, (aid, dt, merch, amt)) in txs.iter().enumerate() {
        let tx_id = format!("btx-{idx}");
        app.seed_tx(SeedTx::new(aid, dt, merch, *amt).id(&tx_id))
            .await;
    }

    // Add a stale manual bill_payments row for YouTube Premium in 2026-12 (simulating old bug workaround):
    // real tx on 2026-10-06 MUST still anchor YouTube Premium to October!
    sqlx::query(
        "INSERT INTO bill_payments (id, bill_id, billing_month, due_date, paid_date, amount_cents, status)
         VALUES ('stale-yt', ?1, '2026-12', '2026-12-06', '2026-12-16', 16000, 'paid')",
    )
    .bind(&yt_id)
    .execute(app.pool())
    .await
    .unwrap();

    let as_of = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();

    // ── Evaluate December 2026 (as of Dec 16, 2026) ──
    let dec = compute_bills_for_month_as_of(app.pool(), "2026-12", as_of)
        .await
        .unwrap();

    // YouTube Premium: annual Oct 6 -> NOT due in Dec, cycle_paid = true, next due 2027-10-06!
    let yt = find_bill(&dec, "YouTube Premium");
    assert_eq!(yt.status, "not_due");
    assert!(!yt.is_due_in_period);
    assert!(yt.cycle_paid);
    assert_eq!(yt.due_date, "2027-10-06");
    assert_eq!(
        yt.monthly_equivalent_cents,
        (16_879.0_f64 / 12.0).round() as i64
    );

    // Trash: quarterly Sep 30 -> DUE Dec 30 -> upcoming (not overdue!)
    let trash = find_bill(&dec, "Trash");
    assert_eq!(trash.status, "upcoming");
    assert!(trash.is_due_in_period);
    assert_eq!(trash.due_date, "2026-12-30");
    assert_eq!(trash.monthly_equivalent_cents, 2_500);

    // Auto Insurance: semiannual Apr 15 & Oct 15 -> NOT due in Dec, paid Oct 15 -> cycle_paid = true!
    let ins = find_bill(&dec, "Auto Insurance");
    assert_eq!(ins.status, "not_due");
    assert!(!ins.is_due_in_period);
    assert!(ins.cycle_paid);
    assert_eq!(ins.due_date, "2027-04-15");
    assert_eq!(ins.monthly_equivalent_cents, 10_000);

    // Rent: due Dec 1, paid early Nov 30 -> PAID (NOT overdue!)
    let rent = find_bill(&dec, "Rent");
    assert_eq!(rent.status, "paid");
    assert_eq!(rent.paid_date.as_deref(), Some("2026-11-30"));

    // Mortgage: due Dec 4, checking statements only through Nov 30 -> AWAITING (NOT overdue!)
    let mort_dec = find_bill(&dec, "Mortgage");
    assert_eq!(mort_dec.status, "awaiting");
    assert_eq!(mort_dec.data_through.as_deref(), Some("2026-11-30"));

    // Lawn Care: biweekly Dec 4 (paid) & Dec 18 (upcoming) -> upcoming for Dec 18, 1/2 paid!
    let lawn = find_bill(&dec, "Lawn Care");
    assert_eq!(lawn.status, "upcoming");
    assert_eq!(lawn.due_date, "2026-12-18");
    assert_eq!(lawn.occurrences_in_period, 2);
    assert_eq!(lawn.paid_occurrences, 1);

    // Electric: due_day=15, posts on 1st–3rd -> due_day_mismatch = true!
    let elec_dec = find_bill(&dec, "Electric");
    assert!(elec_dec.due_day_mismatch);
    assert!(elec_dec.typical_day.unwrap() <= 4);

    // ── Evaluate November 2026 (as of Dec 16, 2026) ──
    let nov = compute_bills_for_month_as_of(app.pool(), "2026-11", as_of)
        .await
        .unwrap();

    // Trash paid Sep 30 -> NOT due in Nov, cycle_paid = true (NOT overdue!)
    let trash_nov = find_bill(&nov, "Trash");
    assert_eq!(trash_nov.status, "not_due");
    assert!(trash_nov.cycle_paid);
    assert_eq!(trash_nov.due_date, "2026-12-30");

    // Mortgage unpaid Nov 4, checking statements imported through Nov 30 -> genuinely OVERDUE!
    let mort_nov = find_bill(&nov, "Mortgage");
    assert_eq!(mort_nov.status, "overdue");

    // Electric in Sep 2026 (due_day=15, paid Sep 1) -> STILL PAID!
    let sep = compute_bills_for_month_as_of(app.pool(), "2026-09", as_of)
        .await
        .unwrap();
    let elec_sep = find_bill(&sep, "Electric");
    assert_eq!(elec_sep.status, "paid");
    assert_eq!(elec_sep.paid_date.as_deref(), Some("2026-09-01"));

    // 5. Test Mark Paid + Undo Mark Paid via HTTP API
    let (status, _) = app
        .post_json(
            &format!("/api/v1/bills/{mort_id}/pay"),
            json!({
                "billing_month": "2026-12",
                "due_date": "2026-12-04",
                "amount_cents": 250_000
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let dec2 = compute_bills_for_month_as_of(app.pool(), "2026-12", as_of)
        .await
        .unwrap();
    let mort_paid = find_bill(&dec2, "Mortgage");
    assert_eq!(mort_paid.status, "paid");
    assert!(mort_paid.manual_payment_id.is_some());

    let (status, body) = app
        .delete_json(&format!("/api/v1/bills/{mort_id}/pay?month=2026-12"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["removed"], 1);

    let dec3 = compute_bills_for_month_as_of(app.pool(), "2026-12", as_of)
        .await
        .unwrap();
    assert_eq!(find_bill(&dec3, "Mortgage").status, "awaiting");
}
