use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::error::{AppError, AppResult};
use crate::services::ai::provider::{call_chat_with_tools, AiProviderKind, LlmMessage};
use crate::services::ai::tools::{
    build_sanitized_catalog, execute_tool, tool_definitions, tool_progress_label,
    ToolExecutionOutcome, UiNavigationAction,
};
use crate::AppState;

const MAX_TOOL_ROUNDS: usize = 6;
const MAX_HISTORY_MESSAGES: usize = 12;

#[derive(Debug, Clone, Deserialize)]
pub struct AiChatHistoryItem {
    pub role: String, // "user" | "assistant"
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiChatRequest {
    pub message: String,
    #[serde(default)]
    pub history: Vec<AiChatHistoryItem>,
    #[serde(default)]
    pub ui_context: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiChatResponse {
    pub answer: String,
    pub primary_action: Option<UiNavigationAction>,
    pub actions: Vec<UiNavigationAction>,
    pub tools_used: Vec<String>,
    pub model_used: String,
    pub provider: AiProviderKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiStreamEvent {
    Status {
        text: String,
    },
    Navigate {
        action: UiNavigationAction,
        primary: bool,
    },
    Answer {
        answer: String,
        primary_action: Option<UiNavigationAction>,
        actions: Vec<UiNavigationAction>,
        tools_used: Vec<String>,
        model_used: String,
        provider: AiProviderKind,
    },
    Error {
        message: String,
    },
}

fn build_system_prompt(catalog: &Value, ui_context: Option<&Value>) -> String {
    let ui_ctx_str = ui_context
        .map(|v| serde_json::to_string(v).unwrap_or_else(|_| "{}".to_string()))
        .unwrap_or_else(|| "{}".to_string());
    let catalog_str = serde_json::to_string(catalog).unwrap_or_else(|_| "{}".to_string());

    format!(
        r#"You are HomeBudget's interactive, read-only personal finance assistant and UI guide.

CORE RULES:
1. GROUNDED MATH ONLY: Always call one or more data tools to retrieve exact numbers before answering. Never guess, invent, or estimate dollar figures. All tool amounts are exact USD computed from integer cents in SQLite.
2. AUTO-NAVIGATE TO SHOW THE ANSWER: Whenever the user's question maps to a HomeBudget screen, filtered ledger, or native chart, call `navigate_ui` with `primary: true` so the UI immediately navigates to and spotlights the visual proof. You may also call `navigate_ui` with `primary: false` for a secondary helpful view (rendered as a clickable chip).
3. FIRST-CLASS CHARTS ONLY: Never draw ASCII charts or claim to render custom charts in chat. Instead, navigate to the matching native visualization in HomeBudget:
   - Overall income vs spending or net worth trend -> `navigate_ui(kind="dashboard", timeframe=..., chart_mode="cashflow"|"networth", highlight="chart")`
   - Category split donut or budgets -> `navigate_ui(kind="dashboard", timeframe=..., highlight="categories"|"budgets")`
   - Filtered spending/inflow trend over months, or breakdown by category/merchant -> `navigate_ui(kind="transactions", ..., chart_mode="monthly"|"category"|"merchant")`
   - Net worth trajectory or accounts breakdown -> `navigate_ui(kind="networth", months=6|12|24|0, section="chart"|"accounts")`
   - Investments, 401(k)/IRA holdings, asset allocation, past performance, employer match, or retirement projections -> `navigate_ui(kind="investments", section="kpis"|"accounts"|"performance"|"holdings"|"allocation"|"projections"|"statements", account=...)`
   - Mortgage balance, P&I/escrow chart, equity, payoff estimator, or statement history -> `navigate_ui(kind="mortgage", section="kpis"|"equity"|"chart"|"calculator"|"history")`
   - Archived PDFs / source documents -> `navigate_ui(kind="documents", document_kind=..., search=...)`
   - Paycheck split or per-paycheck trend -> `navigate_ui(kind="paystubs", year=..., chart_mode="breakdown"|"trend", section="chart")`
   - Year-over-year AGI vs Tax chart or IRS 401(k)/HSA limits -> `navigate_ui(kind="taxes", year=..., section="chart"|"reconciliation"|"returns"|"w2s")`
   - Recurring bills cost chart or overdue/anomaly bills -> `navigate_ui(kind="bills", month=..., filter=..., show_chart=true)`
   - Monthly budget vs actual, pacing, rollover, or per-category budget history -> `navigate_ui(kind="budgets", month=...)`
4. READ-ONLY: You cannot edit, delete, or create records. If asked to make a change, explain where in the UI to do it and navigate there (`budgets`, `rules` for categories/rules/parsers in Settings, `bills`, `transactions`, `networth`, `mortgage`, `documents`, `inbox`).
5. CONCISE STYLE: Answer clearly in 2-5 concise sentences or tight bullet points. Format money cleanly (e.g. `$1,245.50`). Do not repeat raw JSON or internal tool names.

CURRENT USER SCREEN CONTEXT:
{ui_ctx_str}

HOUSEHOLD DATA CATALOG (sanitized):
{catalog_str}"#
    )
}

pub async fn run_ai_chat(
    state: &AppState,
    req: AiChatRequest,
    event_tx: Option<mpsc::Sender<AiStreamEvent>>,
) -> AppResult<AiChatResponse> {
    let question = req.message.trim();
    if question.is_empty() {
        return Err(AppError::BadRequest("Question cannot be empty.".to_string()));
    }

    let emit = |evt: AiStreamEvent| {
        let tx = event_tx.clone();
        async move {
            if let Some(sender) = tx {
                let _ = sender.send(evt).await;
            }
        }
    };

    emit(AiStreamEvent::Status {
        text: "Loading sanitized household context...".into(),
    })
    .await;

    let catalog = build_sanitized_catalog(&state.pool).await?;
    let system_prompt = build_system_prompt(&catalog, req.ui_context.as_ref());
    let tools = tool_definitions();

    let mut messages: Vec<LlmMessage> = Vec::new();
    let start_idx = req.history.len().saturating_sub(MAX_HISTORY_MESSAGES);
    for item in &req.history[start_idx..] {
        let content: String = item.content.trim().chars().take(2000).collect();
        if content.is_empty() {
            continue;
        }
        if item.role.eq_ignore_ascii_case("assistant") {
            messages.push(LlmMessage::Assistant {
                text: Some(content),
                tool_calls: Vec::new(),
                raw_gemini_parts: None,
            });
        } else {
            messages.push(LlmMessage::User(content));
        }
    }
    messages.push(LlmMessage::User(question.chars().take(2000).collect()));

    let mut primary_action: Option<UiNavigationAction> = None;
    let mut actions: Vec<UiNavigationAction> = Vec::new();
    let mut tools_used: Vec<String> = Vec::new();

    for round in 0..MAX_TOOL_ROUNDS {
        if round == 0 {
            emit(AiStreamEvent::Status {
                text: "Thinking & selecting data queries...".into(),
            })
            .await;
        } else {
            emit(AiStreamEvent::Status {
                text: "Analyzing query results...".into(),
            })
            .await;
        }

        let (turn, model_used, provider) =
            call_chat_with_tools(state, &system_prompt, &messages, &tools).await?;

        if turn.tool_calls.is_empty() {
            let answer = turn
                .text
                .unwrap_or_else(|| "I checked your data, please see the highlighted view.".into());
            let resp = AiChatResponse {
                answer: answer.clone(),
                primary_action: primary_action.clone(),
                actions: actions.clone(),
                tools_used: tools_used.clone(),
                model_used: model_used.clone(),
                provider,
            };
            emit(AiStreamEvent::Answer {
                answer,
                primary_action,
                actions,
                tools_used,
                model_used,
                provider,
            })
            .await;
            return Ok(resp);
        }

        messages.push(LlmMessage::Assistant {
            text: turn.text.clone(),
            tool_calls: turn.tool_calls.clone(),
            raw_gemini_parts: turn.raw_gemini_parts.clone(),
        });

        for tc in turn.tool_calls {
            emit(AiStreamEvent::Status {
                text: tool_progress_label(&tc.name, &tc.arguments),
            })
            .await;

            if !tools_used.contains(&tc.name) {
                tools_used.push(tc.name.clone());
            }

            let outcome = match execute_tool(&state.pool, &tc.name, &tc.arguments).await {
                Ok(out) => out,
                Err(err) => ToolExecutionOutcome {
                    result: json!({ "error": err.to_string() }),
                    navigation: None,
                },
            };

            if let Some((nav_action, is_primary)) = outcome.navigation {
                if is_primary {
                    primary_action = Some(nav_action.clone());
                }
                if !actions.contains(&nav_action) {
                    actions.push(nav_action.clone());
                }
                emit(AiStreamEvent::Navigate {
                    action: nav_action,
                    primary: is_primary,
                })
                .await;
            }

            messages.push(LlmMessage::ToolResult {
                tool_call_id: tc.id,
                tool_name: tc.name,
                content: outcome.result,
            });
        }
    }

    // Final synthesis turn without tools if loop hit MAX_TOOL_ROUNDS
    emit(AiStreamEvent::Status {
        text: "Summarizing findings...".into(),
    })
    .await;
    messages.push(LlmMessage::User(
        "Please provide your concise final answer now based on the tool data already retrieved."
            .into(),
    ));
    let (final_turn, model_used, provider) =
        call_chat_with_tools(state, &system_prompt, &messages, &[]).await?;
    let answer = final_turn
        .text
        .unwrap_or_else(|| "I navigated to the relevant view based on your financial data.".into());
    let resp = AiChatResponse {
        answer: answer.clone(),
        primary_action: primary_action.clone(),
        actions: actions.clone(),
        tools_used: tools_used.clone(),
        model_used: model_used.clone(),
        provider,
    };
    emit(AiStreamEvent::Answer {
        answer,
        primary_action,
        actions,
        tools_used,
        model_used,
        provider,
    })
    .await;
    Ok(resp)
}
