//! Integration tests for transaction summary queries, PII redaction in read-only AI tools,
//! and end-to-end OpenAI-compatible AI insights, chat tool-calling, and SSE streaming against
//! an in-process mock HTTP server.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::Json;
use http_body_util::BodyExt;
use serde_json::{json, Value};

use crate::common::{setup_authenticated_app, SeedTx};

#[tokio::test]
async fn test_transactions_summary_and_openai_compatible_ai_assistant_flow() {
    let app = setup_authenticated_app().await;

    // 1. Seed an account, categories, transactions (including PII in notes), and a W-2 with employee_name
    let (status, acct) = app
        .post_json(
            "/api/v1/accounts",
            json!({
                "name": "Chase Sapphire",
                "institution": "Chase",
                "account_type": "credit_card",
                "last_four": "9988",
                "current_balance_cents": 120000
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let acct_id = acct["id"].as_str().unwrap().to_string();

    let groc_cat_id = app.category_id("Groceries").await;
    let dining_cat_id = app.category_id("Dining & Coffee").await;

    app.seed_tx(
        SeedTx::new(&acct_id, "2026-10-12", "Trader Joes", -14500)
            .id("tx-a")
            .raw_description("TRADER JOES #101 ACCT 9988776655")
            .category(&groc_cat_id)
            .notes("SSN 123-45-6789 weekly groceries"),
    )
    .await;
    app.seed_tx(
        SeedTx::new(&acct_id, "2026-11-18", "Whole Foods", -22000)
            .id("tx-b")
            .raw_description("WHOLE FOODS MKT")
            .category(&groc_cat_id)
            .notes("Holiday groceries"),
    )
    .await;
    app.seed_tx(
        SeedTx::new(&acct_id, "2026-11-22", "Sweetgreen", -2450)
            .id("tx-c")
            .raw_description("SWEETGREEN #04")
            .category(&dining_cat_id)
            .notes("Lunch"),
    )
    .await;

    sqlx::query(
        r#"
        INSERT INTO w2_forms (id, tax_year, employer, employee_name, box1_wages_cents, box2_fed_tax_cents, box12_401k_trad_cents)
        VALUES ('w2-1', 2025, 'Acme Corp', 'Secret Employee Name', 15000000, 2800000, 2300000)
        "#,
    )
    .execute(app.pool())
    .await
    .unwrap();

    // 2. Verify GET /api/v1/transactions/summary and min_amount / sort_by filters
    let (status, summary) = app
        .get_json(&format!(
            "/api/v1/transactions/summary?category_id={groc_cat_id}&min_amount_cents=10000"
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary["total"], 2);
    assert_eq!(summary["total_outflow_cents"], 36500);
    assert_eq!(summary["by_month"].as_array().unwrap().len(), 2);
    assert_eq!(summary["by_month"][0]["month"], "2026-10");
    assert_eq!(summary["by_month"][0]["spending_cents"], 14500);
    assert_eq!(summary["by_month"][1]["month"], "2026-11");
    assert_eq!(summary["by_month"][1]["spending_cents"], 22000);

    let (status, sorted) = app
        .get_json("/api/v1/transactions?sort_by=amount_desc&min_amount_cents=10000")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sorted["items"][0]["merchant"], "Whole Foods");
    assert_eq!(sorted["items"][1]["merchant"], "Trader Joes");

    // 3. Verify sanitized tool output omits PII (employee_name, raw_description, SSN)
    let tax_out =
        homebudget::services::ai::tools::execute_tool(app.pool(), "get_taxes", &json!({}))
            .await
            .unwrap();
    let tax_str = serde_json::to_string(&tax_out.result).unwrap();
    assert!(!tax_str.contains("Secret Employee Name"));
    assert!(tax_str.contains("150000.0"));

    let tx_out = homebudget::services::ai::tools::execute_tool(
        app.pool(),
        "query_transactions",
        &json!({ "category": "Groceries" }),
    )
    .await
    .unwrap();
    let tx_str = serde_json::to_string(&tx_out.result).unwrap();
    assert!(!tx_str.contains("123-45-6789"));
    assert!(!tx_str.contains("9988776655"));
    assert!(tx_str.contains("[REDACTED-SSN]"));
    assert_eq!(tx_out.result["total_outflow_dollars"], 365.0);

    // 4. Spin up a local mock OpenAI-compatible HTTP server to test full routing
    let captured_tool_results = Arc::new(tokio::sync::Mutex::new(Vec::<Value>::new()));
    let chat_round = Arc::new(AtomicUsize::new(0));
    let cap_clone = captured_tool_results.clone();
    let round_clone = chat_round.clone();

    let mock_router = axum::Router::new()
        .route(
            "/v1/models",
            get(|| async {
                Json(json!({
                    "object": "list",
                    "data": [{ "id": "local-qwen-2.5" }]
                }))
            }),
        )
        .route(
            "/v1/chat/completions",
            post(move |Json(body): Json<Value>| {
                let cap = cap_clone.clone();
                let round_ctr = round_clone.clone();
                async move {
                    // Distinguish structured insights call (no tools) vs assistant tool call
                    if body.get("tools").is_none() {
                        return Json(json!({
                            "model": "local-qwen-2.5",
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": json!({
                                        "headline": "Local OpenAI insights routed cleanly.",
                                        "highlights": ["Groceries totaled $365.00"],
                                        "watchouts": ["Watch Q4 grocery spend"],
                                        "actionable_tips": ["Review monthly budget"]
                                    }).to_string()
                                }
                            }]
                        }));
                    }

                    // Check if tool results are already present in messages
                    let msgs = body["messages"].as_array().cloned().unwrap_or_default();
                    let has_tool_result = msgs.iter().any(|m| m["role"] == "tool");
                    if !has_tool_result {
                        round_ctr.fetch_add(1, Ordering::SeqCst);
                        return Json(json!({
                            "model": "local-qwen-2.5",
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": null,
                                    "tool_calls": [
                                        {
                                            "id": "call_1",
                                            "type": "function",
                                            "function": {
                                                "name": "query_transactions",
                                                "arguments": "{\"category\":\"Groceries\"}"
                                            }
                                        },
                                        {
                                            "id": "call_2",
                                            "type": "function",
                                            "function": {
                                                "name": "navigate_ui",
                                                "arguments": "{\"kind\":\"transactions\",\"label\":\"Groceries Monthly Chart\",\"primary\":true,\"category\":\"Groceries\",\"chart_mode\":\"monthly\"}"
                                            }
                                        }
                                    ]
                                }
                            }]
                        }));
                    }

                    for m in msgs.iter().filter(|m| m["role"] == "tool") {
                        cap.lock().await.push(m.clone());
                    }

                    Json(json!({
                        "model": "local-qwen-2.5",
                        "choices": [{
                            "message": {
                                "role": "assistant",
                                "content": "You spent **$365.00** on Groceries across 2 transactions. I opened the filtered Groceries Monthly chart for you."
                            }
                        }]
                    }))
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mock_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, mock_router).await;
    });

    // 5. Configure HomeBudget to use the local OpenAI-compatible server
    let base_url = format!("http://{addr}/v1");
    let (status, ai_st) = app
        .post_json(
            "/api/v1/ai/config",
            json!({
                "provider": "openai_compatible",
                "openai_base_url": base_url
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ai_st["enabled"], true);
    assert_eq!(ai_st["provider"], "openai_compatible");
    assert_eq!(ai_st["analysis_model"], "local-qwen-2.5");
    assert_eq!(ai_st["available_count"], 1);

    // 6. Verify existing /api/v1/ai/insights routes through the OpenAI-compatible layer!
    let (status, ins) = app.post_empty("/api/v1/ai/insights?month=2026-11").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ins["model_used"], "local-qwen-2.5");
    assert_eq!(ins["headline"], "Local OpenAI insights routed cleanly.");

    // 7. Verify POST /api/v1/ai/chat executes tool loop, resolves Groceries UUID, and returns primary_action
    let (status, chat) = app
        .post_json(
            "/api/v1/ai/chat",
            json!({
                "message": "How much did I spend on Groceries? Chart it by month.",
                "history": [],
                "ui_context": { "active_page": "dashboard" }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(chat["provider"], "openai_compatible");
    assert_eq!(chat["model_used"], "local-qwen-2.5");
    assert!(chat["answer"].as_str().unwrap().contains("$365.00"));
    assert_eq!(chat["primary_action"]["kind"], "transactions");
    assert_eq!(chat["primary_action"]["category_id"], groc_cat_id);
    assert_eq!(chat["primary_action"]["chart_mode"], "monthly");

    // Verify tool results fed to the model contained zero raw SSNs
    {
        let cap_guard = captured_tool_results.lock().await;
        assert_eq!(cap_guard.len(), 2);
        let combined = serde_json::to_string(&*cap_guard).unwrap();
        assert!(!combined.contains("123-45-6789"));
    }

    // 8. Verify SSE stream endpoint emits status, navigate, and answer frames
    let res = app
        .post_raw(
            "/api/v1/ai/chat/stream",
            json!({
                "message": "Chart my Groceries spending",
                "history": []
            }),
        )
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let sse_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let sse_text = String::from_utf8_lossy(&sse_bytes);
    assert!(sse_text.contains(r#""type":"status""#));
    assert!(sse_text.contains(r#""type":"navigate""#));
    assert!(sse_text.contains(r#""type":"answer""#));

    mock_handle.abort();
}
