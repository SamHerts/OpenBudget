use std::time::Duration;

use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::services::ai::provider::{
    extract_json_payload, LlmMessage, LlmToolCall, LlmToolDefinition, LlmTurnResult,
};

const OPENAI_MODELS_TIMEOUT: Duration = Duration::from_secs(10);
const OPENAI_CHAT_TIMEOUT: Duration = Duration::from_secs(90);

/// Normalizes an OpenAI-compatible base URL:
/// - Trims whitespace and trailing slashes
/// - Appends `/v1` when the URL has only scheme + host[:port] (e.g. `http://localhost:11434`)
pub fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    let after_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(trimmed);
    if !after_scheme.contains('/') {
        format!("{trimmed}/v1")
    } else {
        trimmed.to_string()
    }
}

fn attach_auth(
    builder: reqwest::RequestBuilder,
    api_key: Option<&str>,
) -> reqwest::RequestBuilder {
    if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        builder.bearer_auth(key)
    } else {
        builder
    }
}

/// Discovers model IDs via `GET {base_url}/models`.
pub async fn discover_openai_models(
    http: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
) -> Vec<String> {
    let base = normalize_base_url(base_url);
    if base.is_empty() {
        return Vec::new();
    }
    let url = format!("{base}/models");
    let req = attach_auth(http.get(&url).timeout(OPENAI_MODELS_TIMEOUT), api_key);
    let Ok(resp) = req.send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };

    let mut out = Vec::new();
    if let Some(arr) = val["data"].as_array() {
        for item in arr {
            if let Some(id) = item["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                // Skip pure embedding/reranker models when auto-picking chat models
                let lower = id.to_ascii_lowercase();
                if lower.contains("embed") || lower.contains("rerank") || lower.contains("whisper")
                {
                    continue;
                }
                if !out.iter().any(|existing| existing == id) {
                    out.push(id.to_string());
                }
            }
        }
    }
    out
}

/// Executes a single-turn structured JSON completion against an OpenAI-compatible server.
/// Automatically retries without `response_format` if a local server rejects it with 400.
pub async fn call_openai_json(
    http: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> AppResult<(String, String)> {
    let base = normalize_base_url(base_url);
    let url = format!("{base}/chat/completions");

    let mut body = json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ],
        "response_format": { "type": "json_object" }
    });

    let mut resp = attach_auth(
        http.post(&url).timeout(OPENAI_CHAT_TIMEOUT).json(&body),
        api_key,
    )
    .send()
    .await
    .map_err(|e| {
        AppError::BadRequest(format!(
            "Failed connecting to OpenAI-compatible server at {base}: {e}"
        ))
    })?;

    if resp.status().as_u16() == 400 || resp.status().as_u16() == 422 {
        // Fallback for local models/servers that reject response_format: json_object
        body.as_object_mut().map(|m| m.remove("response_format"));
        resp = attach_auth(
            http.post(&url).timeout(OPENAI_CHAT_TIMEOUT).json(&body),
            api_key,
        )
        .send()
        .await
        .map_err(|e| {
            AppError::BadRequest(format!(
                "Failed connecting to OpenAI-compatible server at {base}: {e}"
            ))
        })?;
    }

    let status = resp.status();
    if !status.is_success() {
        let err_text = resp.text().await.unwrap_or_default();
        let snippet: String = err_text.chars().take(260).collect();
        return Err(AppError::BadRequest(format!(
            "OpenAI-compatible server ({model}) failed with {status}: {snippet}"
        )));
    }

    let val: Value = resp.json().await.map_err(|e| {
        AppError::Internal(anyhow::anyhow!("Invalid OpenAI-compatible JSON response: {e}"))
    })?;

    let content = val["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| {
            AppError::BadRequest("OpenAI-compatible server returned an empty message.".to_string())
        })?;

    let used_model = val["model"].as_str().unwrap_or(model).to_string();
    Ok((extract_json_payload(content).to_string(), used_model))
}

pub fn build_openai_messages(system_prompt: &str, messages: &[LlmMessage]) -> Vec<Value> {
    let mut out = vec![json!({
        "role": "system",
        "content": system_prompt
    })];

    for msg in messages {
        match msg {
            LlmMessage::User(text) => {
                out.push(json!({
                    "role": "user",
                    "content": text
                }));
            }
            LlmMessage::Assistant {
                text, tool_calls, ..
            } => {
                let mut obj = serde_json::Map::new();
                obj.insert("role".into(), json!("assistant"));
                if let Some(t) = text {
                    obj.insert("content".into(), json!(t));
                } else {
                    obj.insert("content".into(), Value::Null);
                }
                if !tool_calls.is_empty() {
                    let tc_json: Vec<Value> = tool_calls
                        .iter()
                        .map(|tc| {
                            let arg_str = serde_json::to_string(&tc.arguments)
                                .unwrap_or_else(|_| "{}".to_string());
                            json!({
                                "id": tc.id,
                                "type": "function",
                                "function": {
                                    "name": tc.name,
                                    "arguments": arg_str
                                }
                            })
                        })
                        .collect();
                    obj.insert("tool_calls".into(), Value::Array(tc_json));
                }
                out.push(Value::Object(obj));
            }
            LlmMessage::ToolResult {
                tool_call_id,
                tool_name,
                content,
            } => {
                let content_str =
                    serde_json::to_string(content).unwrap_or_else(|_| "{}".to_string());
                out.push(json!({
                    "role": "tool",
                    "tool_call_id": tool_call_id,
                    "name": tool_name,
                    "content": content_str
                }));
            }
        }
    }

    out
}

pub fn build_openai_tools(tools: &[LlmToolDefinition]) -> Vec<Value> {
    tools
        .iter()
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.parameters
                }
            })
        })
        .collect()
}

/// Parses an OpenAI Chat Completions response into `LlmTurnResult`.
/// Includes a resilient inline-JSON tool-call fallback for smaller local models that print
/// `{"name": "<tool>", "arguments": {...}}` in `message.content` instead of `tool_calls`.
pub fn parse_openai_turn_response(val: &Value, allowed_tool_names: &[&str]) -> LlmTurnResult {
    let message = &val["choices"][0]["message"];
    let mut text = message["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut tool_calls = Vec::new();
    if let Some(arr) = message["tool_calls"].as_array() {
        for (idx, tc) in arr.iter().enumerate() {
            let id = tc["id"]
                .as_str()
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("call_{idx}"));
            let Some(name) = tc["function"]["name"].as_str() else {
                continue;
            };
            let raw_args = &tc["function"]["arguments"];
            let arguments = if let Some(s) = raw_args.as_str() {
                serde_json::from_str::<Value>(s).unwrap_or_else(|_| json!({}))
            } else if raw_args.is_object() {
                raw_args.clone()
            } else {
                json!({})
            };
            tool_calls.push(LlmToolCall {
                id,
                name: name.to_string(),
                arguments,
            });
        }
    }

    // Fallback: some local Ollama/llama.cpp models emit inline JSON tool call(s) in content
    if tool_calls.is_empty()
        && let Some(ref content_str) = text
    {
        let candidate = extract_json_payload(content_str);
        if let Ok(parsed) = serde_json::from_str::<Value>(candidate) {
            let mut extracted = Vec::new();
            let items: Vec<&Value> = if let Some(arr) = parsed.as_array() {
                arr.iter().collect()
            } else if parsed.is_object() {
                vec![&parsed]
            } else {
                Vec::new()
            };

            for (idx, item) in items.into_iter().enumerate() {
                if let Some(name) = item["name"].as_str()
                    && allowed_tool_names.contains(&name)
                {
                    let args = item
                        .get("arguments")
                        .or_else(|| item.get("parameters"))
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    extracted.push(LlmToolCall {
                        id: format!("inline_call_{idx}"),
                        name: name.to_string(),
                        arguments: args,
                    });
                }
            }

            if !extracted.is_empty() {
                tool_calls = extracted;
                text = None;
            }
        }
    }

    LlmTurnResult {
        text,
        tool_calls,
        raw_gemini_parts: None,
    }
}

pub async fn call_openai_chat_with_tools(
    http: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    messages: &[LlmMessage],
    tools: &[LlmToolDefinition],
) -> AppResult<(LlmTurnResult, String)> {
    let base = normalize_base_url(base_url);
    let url = format!("{base}/chat/completions");

    let oa_messages = build_openai_messages(system_prompt, messages);
    let oa_tools = build_openai_tools(tools);
    let body = json!({
        "model": model,
        "temperature": 0.15,
        "messages": oa_messages,
        "tools": oa_tools,
        "tool_choice": "auto"
    });

    let resp = attach_auth(
        http.post(&url).timeout(OPENAI_CHAT_TIMEOUT).json(&body),
        api_key,
    )
    .send()
    .await
    .map_err(|e| {
        AppError::BadRequest(format!(
            "Failed connecting to OpenAI-compatible server at {base}: {e}"
        ))
    })?;

    let status = resp.status();
    if !status.is_success() {
        let err_text = resp.text().await.unwrap_or_default();
        let snippet: String = err_text.chars().take(300).collect();
        return Err(AppError::BadRequest(format!(
            "OpenAI-compatible server ({model}) failed ({status}): {snippet}"
        )));
    }

    let val: Value = resp.json().await.map_err(|e| {
        AppError::Internal(anyhow::anyhow!("Invalid OpenAI-compatible JSON response: {e}"))
    })?;
    let used_model = val["model"].as_str().unwrap_or(model).to_string();
    let allowed_names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    let turn = parse_openai_turn_response(&val, &allowed_names);
    Ok((turn, used_model))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_base_url() {
        assert_eq!(
            normalize_base_url("http://localhost:11434"),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            normalize_base_url("http://localhost:11434/"),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            normalize_base_url("http://192.168.1.50:11434/v1/"),
            "http://192.168.1.50:11434/v1"
        );
        assert_eq!(
            normalize_base_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1"
        );
    }

    #[test]
    fn test_parse_openai_standard_and_inline_tool_calls() {
        let std_resp = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "call_abc",
                        "type": "function",
                        "function": {
                            "name": "query_transactions",
                            "arguments": "{\"category\":\"Groceries\"}"
                        }
                    }]
                }
            }]
        });
        let turn = parse_openai_turn_response(&std_resp, &["query_transactions", "navigate_ui"]);
        assert_eq!(turn.tool_calls.len(), 1);
        assert_eq!(turn.tool_calls[0].id, "call_abc");
        assert_eq!(turn.tool_calls[0].name, "query_transactions");
        assert_eq!(turn.tool_calls[0].arguments["category"], "Groceries");

        // Inline JSON fallback for smaller local models
        let inline_resp = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "```json\n{\"name\": \"navigate_ui\", \"arguments\": {\"kind\": \"bills\", \"filter\": \"anomalies\"}}\n```"
                }
            }]
        });
        let turn2 = parse_openai_turn_response(&inline_resp, &["query_transactions", "navigate_ui"]);
        assert_eq!(turn2.tool_calls.len(), 1);
        assert_eq!(turn2.tool_calls[0].name, "navigate_ui");
        assert_eq!(turn2.tool_calls[0].arguments["kind"], "bills");
        assert!(turn2.text.is_none());
    }
}
