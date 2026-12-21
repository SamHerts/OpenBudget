//! Integration tests for Investments overview, committed document backfill & idempotent sync,
//! holdings CRUD, retirement projection settings persistence, and the `get_investments` AI tool.

use axum::http::StatusCode;
use serde_json::json;

use crate::common::setup_authenticated_app;

#[tokio::test]
async fn test_investments_overview_statements_holdings_sync_and_projections() {
    let app = setup_authenticated_app().await;

    // 1. Create brokerage + 401(k) accounts
    let brok_id = app
        .seed_account(
            "M1 Individual Brokerage",
            "M1 Finance",
            "investment",
            1_000_000,
        )
        .await;
    let k401_id = app
        .seed_account("Schwab 401k", "Charles Schwab", "retirement", 1_273_144)
        .await;

    // 2. Seed an already-committed Schwab 401k document (mimics pre-existing user archive)
    let schwab_text = "\
YOUR SAVINGS PLAN FOR EMPLOYEES AT ORNL STATEMENT
Period covered: JULY 1, 2026 TO SEPTEMBER 30, 2026
Your Account Value                                        $12,731.44
Change in Plan Account Value
                                                 This Period               This Year
Beginning Value                                 $11,540.27                $8,312.05
Your Contributions                                  715.38                 2,146.14
Employer Contributions                                357.69                1,073.07
Plan Administration and Other                          (6.50)                 (22.50)
Gain/Loss/Net Income                                124.60                1,222.68
Ending Value                                    $12,731.44              $12,731.44
Vested Amount                                    $8,540.19
Schwab Retirement Plan Services, Inc.
\x0c
Asset Allocation and Account Value
STOCKS & STOCK FUNDS                            95%
Large Company                                   75%
ORNL Equity Index Non-Lendable Unit                           736.9000        $13.08               $9,638.65
International / Global                          10%
ORNL MSCI ACWI ex-U.S. Index Non-Le                           100.4200        $13.14                $1,319.52
TOTAL ACCOUNT VALUE                            100%                                               $12,731.44
";
    sqlx::query(
        r#"
        INSERT INTO documents (
            id, original_filename, stored_path, mime_type, file_size_bytes, sha256,
            source, document_kind, parser_used, account_id, status, extracted_text, statement_date
        )
        VALUES ('doc-schwab-q3', 'Schwab 401k - Sep 2026.pdf', '2026/12/schwab.pdf', 'application/pdf', 1024, 'sha-schwab-q3',
            'upload', 'balance_statement', 'Charles Schwab 401(k) Statement Parser', ?1, 'committed', ?2, '2026-09-30')
        "#,
    )
    .bind(&k401_id)
    .bind(schwab_text)
    .execute(app.pool())
    .await
    .unwrap();

    // 3. First GET /api/v1/investments/overview should auto-backfill committed Schwab statement + holdings!
    let (status, ov) = app.get_json("/api/v1/investments/overview").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ov["statements"].as_array().unwrap().len(), 1);
    assert_eq!(ov["holdings"].as_array().unwrap().len(), 2);
    assert_eq!(ov["summary"]["ytd_employee_contributions_cents"], 214_614);
    assert_eq!(ov["summary"]["ytd_employer_contributions_cents"], 107_307);
    assert_eq!(ov["summary"]["unvested_cents"], 1_273_144 - 854_019);
    // Detected defaults should pick up monthly 401k & employer match from Schwab statement
    assert_eq!(
        ov["detected_defaults"]["monthly_401k_employee_cents"],
        23_846
    );
    assert_eq!(
        ov["detected_defaults"]["monthly_401k_employer_match_cents"],
        11_923
    );

    // 4. Re-running POST /api/v1/investments/sync-documents should be idempotent (still 1 stmt, 2 holdings)
    let (status, sync_res) = app.post_empty("/api/v1/investments/sync-documents").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sync_res["statements_synced"], 1);
    assert_eq!(sync_res["holdings_synced"], 2);

    // 5. Manually create, patch, and verify holding
    let (status, created_holding) = app
        .post_json(
            "/api/v1/investments/holdings",
            json!({
                "account_id": brok_id,
                "as_of_date": "2026-11-30",
                "symbol": "VOO",
                "name": "Vanguard S&P 500 ETF",
                "quantity": 10.0,
                "price_cents": 67_000,
                "market_value_cents": 670_000,
                "cost_basis_cents": 500_000,
                "est_annual_income_cents": 8_500
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let holding_id = created_holding["id"].as_str().unwrap().to_string();

    let (status, patched) = app
        .patch_json(
            &format!("/api/v1/investments/holdings/{holding_id}"),
            json!({
                "market_value_cents": 700_000,
                "cost_basis_cents": 500_000
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["unrealized_gain_cents"], 200_000);

    // 6. Save retirement projection settings & verify persistence
    let (status, _) = app
        .put_json(
            "/api/v1/investments/projection-settings",
            json!({
                "current_age": 34,
                "retirement_age": 62,
                "annual_salary_cents": 12_000_000,
                "salary_growth_bps": 300,
                "expected_return_bps": 800,
                "inflation_bps": 250,
                "safe_withdrawal_bps": 400,
                "employee_401k_mode": "percent",
                "employee_401k_bps": 600,
                "employee_401k_monthly_cents": 60_000,
                "employer_match_mode": "formula",
                "employer_match_rate_bps": 5000,
                "employer_match_cap_bps": 600,
                "employer_base_bps": 200,
                "employer_match_monthly_cents": 30_000,
                "ira_monthly_cents": 58_333,
                "brokerage_monthly_cents": 50_000,
                "hsa_monthly_cents": 30_000,
                "extra_monthly_cents": 25_000,
                "annual_lump_sum_cents": 500_000,
                "enforce_irs_401k_cap": true,
                "included_account_ids": [brok_id, k401_id]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, ov2) = app.get_json("/api/v1/investments/overview").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ov2["projection_settings"]["current_age"], 34);
    assert_eq!(ov2["projection_settings"]["retirement_age"], 62);
    assert_eq!(ov2["projection_settings"]["extra_monthly_cents"], 25_000);
    assert_eq!(ov2["summary"]["total_unrealized_gain_cents"], 200_000);

    // 7. Verify AI get_investments tool returns sanitized summary without error
    let ai_out =
        homebudget::services::ai::tools::execute_tool(app.pool(), "get_investments", &json!({}))
            .await
            .unwrap();
    assert_eq!(ai_out.result["summary"]["total_portfolio_dollars"], 22731.44);
    assert!(!ai_out.result["top_holdings"].as_array().unwrap().is_empty());

    // 8. Delete holding
    let (status, _) = app
        .delete_json(&format!("/api/v1/investments/holdings/{holding_id}"))
        .await;
    assert_eq!(status, StatusCode::OK);
}
