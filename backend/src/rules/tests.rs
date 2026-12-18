use super::*;
use crate::db::models::Category;

#[test]
fn test_tier2_merchant_memory_exact_and_token_similarity() {
    let history = vec![
        (
            "Trader Joe's #412".to_string(),
            "TRADER JOE'S #412 RIVERTON TN".to_string(),
            "cat_groceries".to_string(),
            false,
        ),
        (
            "Metro Util Board -Cub Paymnt".to_string(),
            "ACH:METRO UTIL BOARD -CUB PAYMNT".to_string(),
            "cat_utilities".to_string(),
            false,
        ),
        (
            "First Command Ba -Banno Xfer".to_string(),
            "ACH:FIRST COMMAND BA -BANNO XFER".to_string(),
            "cat_transfer".to_string(),
            true,
        ),
    ];

    let mem = MerchantMemory::from_history(&history);

    // Exact normalized match ignoring store number (#809 vs #412)
    let m1 = mem
        .predict("Trader Joe's #809", "TRADER JOE'S #809")
        .expect("exact match");
    assert_eq!(m1.category_id, "cat_groceries");
    assert_eq!(m1.source, "exact_history");
    assert!(!m1.is_transfer);

    // Token similarity match on variant wording ("METRO UTIL BOARD AUTOPAY")
    let m2 = mem
        .predict("Metro Util Board", "ACH:METRO UTIL BOARD AUTOPAY")
        .expect("token match");
    assert_eq!(m2.category_id, "cat_utilities");

    // Learned transfer flag carries forward
    let m3 = mem
        .predict("First Command Ba -Banno Xfer", "FIRST COMMAND BA BANNO XFER")
        .expect("transfer match");
    assert_eq!(m3.category_id, "cat_transfer");
    assert!(m3.is_transfer);

    // Unrelated unknown merchant should NOT falsely match
    assert!(mem.predict("Random Coffee Roasters", "RANDOM COFFEE").is_none());
}

#[test]
fn test_natural_language_purchase_classifier() {
    let mk_cat = |id: &str, name: &str, kind: &str| Category {
        id: id.into(),
        name: name.into(),
        kind: kind.into(),
        color: "#6366f1".into(),
        icon: "tag".into(),
        monthly_budget_cents: None,
        sort_order: 10,
        is_system: 0,
        created_at: String::new(),
        rollover_enabled: 0,
        rollover_start_month: None,
        rollover_carry_negative: 0,
        rollover_cap_cents: None,
    };
    let cats = vec![
        mk_cat("c_house", "Housing & Rent", "expense"),
        mk_cat("c_util", "Utilities", "expense"),
        mk_cat("c_groc", "Groceries", "expense"),
        mk_cat("c_dine", "Dining & Coffee", "expense"),
        mk_cat("c_trans", "Transportation & Fuel", "expense"),
        mk_cat("c_home", "Home & Maintenance", "expense"),
        mk_cat("c_xfer", "Transfer", "transfer"),
        mk_cat("c_ccpay", "Credit Card Payment", "transfer"),
        mk_cat("c_fees", "Taxes & Fees", "expense"),
        mk_cat("c_health", "Healthcare", "expense"),
    ];
    let mem = MerchantMemory::default();

    let r1 = classify_purchase_description("water and sewer bill", "HALLSDALE", None, &cats, &[], &mem);
    assert_eq!(r1.category_name.as_deref(), Some("Utilities"));
    assert!(!r1.is_transfer);

    let r2 = classify_purchase_description("monthly car payment", "CREDIT UNION", None, &cats, &[], &mem);
    assert_eq!(r2.category_name.as_deref(), Some("Transportation & Fuel"));

    let r3 = classify_purchase_description("dinner with friends", "VENMO", None, &cats, &[], &mem);
    assert_eq!(r3.category_name.as_deref(), Some("Dining & Coffee"));

    let r4 = classify_purchase_description("house mortgage payment", "PENNYMAC", None, &cats, &[], &mem);
    assert_eq!(r4.category_name.as_deref(), Some("Housing & Rent"));

    let r5 = classify_purchase_description("transfer to savings account", "ALLY", None, &cats, &[], &mem);
    assert_eq!(r5.category_name.as_deref(), Some("Transfer"));
    assert!(r5.is_transfer);

    let r6 = classify_purchase_description("mowing lawn and mulch", "VENMO", None, &cats, &[], &mem);
    assert_eq!(r6.category_name.as_deref(), Some("Home & Maintenance"));

    let r7 = classify_purchase_description("weekly groceries and produce", "TARGET", None, &cats, &[], &mem);
    assert_eq!(r7.category_name.as_deref(), Some("Groceries"));

    let r8 = classify_purchase_description("dentist copay", "CHECK", None, &cats, &[], &mem);
    assert_eq!(r8.category_name.as_deref(), Some("Healthcare"));

    // "Chase Credit Card Fee" must classify as Taxes & Fees (expense, NOT Credit Card Payment transfer!)
    let r9 = classify_purchase_description(
        "Chase Credit Card Fee",
        "Annual Membership Fee",
        Some(-79_500),
        &cats,
        &[],
        &mem,
    );
    assert_eq!(r9.category_name.as_deref(), Some("Taxes & Fees"));
    assert!(!r9.is_transfer);

    // Genuine credit card payment still classifies as Credit Card Payment (transfer)
    let r10 = classify_purchase_description(
        "Chase credit card payment",
        "AUTOMATIC PAYMENT",
        Some(-100_000),
        &cats,
        &[],
        &mem,
    );
    assert_eq!(r10.category_name.as_deref(), Some("Credit Card Payment"));
    assert!(r10.is_transfer);
}

#[test]
fn test_costco_gas_canonical_key_and_propagation_matching() {
    let key = merchant_memory_key("COSTCO GAS #2231 SPRINGFIELD TN");
    assert_eq!(key, "costco gas");
    assert_eq!(merchant_memory_key("Costco Gas #0817"), "costco gas");
    assert_eq!(merchant_memory_key("COSTCO WHSE #2231 SPRINGFIELD TN"), "costco whse");

    assert!(merchants_match_for_propagation(
        &key,
        "Costco Gas #0817",
        "COSTCO GAS #0817 SHELBYVILLE TN"
    ));
    assert!(merchants_match_for_propagation(
        &key,
        "COSTCO GAS 0004129",
        "POS DEBIT COSTCO GAS 0004129"
    ));
    // Must NOT match Costco Warehouse (Groceries)
    assert!(!merchants_match_for_propagation(
        &key,
        "Costco Whse #2231",
        "COSTCO WHSE #2231 SPRINGFIELD TN"
    ));
    // Generic keys must not propagate
    assert!(!merchants_match_for_propagation("check", "Check #102", "CHECK 102"));
}
