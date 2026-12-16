use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;
use tokio::sync::RwLock;

use crate::auth::sha256_hex;
use crate::config::AppConfig;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::services::ai::provider::{
    LlmMessage, LlmToolCall, LlmToolDefinition, LlmTurnResult,
};

static GEMINI_VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^gemini-(\d+)(?:\.(\d+))?").unwrap());

const MODEL_CACHE_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const PER_CANDIDATE_TIMEOUT: Duration = Duration::from_secs(18);

#[derive(Debug, Clone)]
pub struct GeminiModelCache {
    pub key_hash: String,
    pub fetched_at: Instant,
    pub available_models: Vec<String>,
    /// Models temporarily skipped after 403/404/429/503/timeout until `Instant`
    pub cooldowns: HashMap<String, Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiTaskKind {
    /// Fast structured JSON extraction (categorization rule suggestions, PDF assist)
    FastStructured,
    /// Deeper monthly financial synthesis & narrative insights
    DeepAnalysis,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeminiStatus {
    pub enabled: bool,
    pub mode: String, // "auto" or "override"
    pub source: String, // "env", "settings", "disabled"
    pub analysis_model: Option<String>,
    pub fast_model: Option<String>,
    pub available_count: usize,
    pub available_models: Vec<String>,
}

pub async fn resolve_gemini_key(
    pool: &SqlitePool,
    config: &AppConfig,
) -> AppResult<(Option<String>, String)> {
    let db_key = db::get_setting(pool, "gemini_api_key")
        .await?
        .filter(|s| !s.trim().is_empty());

    if let Some(key) = db_key {
        return Ok((Some(key), "settings".to_string()));
    }
    if let Some(ref key) = config.gemini_api_key {
        return Ok((Some(key.clone()), "env".to_string()));
    }
    Ok((None, "disabled".to_string()))
}

fn is_eligible_text_model(name: &str) -> bool {
    let lower = name.to_lowercase();
    if !lower.starts_with("gemini-") {
        return false;
    }
    let blocked = [
        "embedding",
        "imagen",
        "veo",
        "tts",
        "audio",
        "image",
        "nano-banana",
        "lyria",
        "antigravity",
        "omni",
        "live",
        "dialog",
        "transcribe",
        "robotics",
        "computer-use",
        "aqa",
        "vision",
        "deep-research",
        "customtools",
    ];
    !blocked.iter().any(|b| lower.contains(b))
}

fn parse_version(name: &str) -> (u32, u32) {
    if let Some(cap) = GEMINI_VERSION_RE.captures(name) {
        let major = cap[1].parse::<u32>().unwrap_or(0);
        let minor = cap
            .get(2)
            .and_then(|m| m.as_str().parse::<u32>().ok())
            .unwrap_or(0);
        (major, minor)
    } else {
        (0, 0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelTier {
    Hydrogen,
    Flash,
    FlashLite,
    ProNeon,
    Other,
}

fn classify_tier(lower: &str) -> ModelTier {
    if lower.contains("hydrogen") {
        ModelTier::Hydrogen
    } else if lower.contains("flash-lite") || lower.contains("lite") {
        ModelTier::FlashLite
    } else if lower.contains("flash") {
        ModelTier::Flash
    } else if lower.contains("neon") || lower.contains("pro") || lower.contains("carbon") {
        ModelTier::ProNeon
    } else {
        ModelTier::Other
    }
}

fn model_version_score(lower: &str) -> i64 {
    if lower == "gemini-flash-latest"
        || lower == "gemini-flash-lite-latest"
        || lower == "gemini-pro-latest"
    {
        return 39_500;
    }
    let (major, minor) = parse_version(lower);
    let mut score = (major as i64) * 10_000 + (minor as i64) * 500;
    if lower.contains("preview") || lower.contains("-exp") || lower.contains("alpha") {
        score -= 200;
    } else {
        score += 100;
    }
    if lower.contains("neon") {
        score += 60;
    }
    score
}

/// Build a **tier-diversified** ranked candidate list from live discovered Gemini models.
/// Ensures fallback immediately crosses quota/load tiers (Hydrogen → Flash → Flash-Lite → Pro/Neon)
/// rather than exhausting retries on 4 models from the same rate-limited tier.
pub fn rank_models_for_task(models: &[String], task: AiTaskKind) -> Vec<String> {
    let mut by_tier: HashMap<&'static str, Vec<(i64, String)>> = HashMap::new();

    for raw in models {
        let clean = raw.strip_prefix("models/").unwrap_or(raw).to_string();
        if !is_eligible_text_model(&clean) {
            continue;
        }
        let lower = clean.to_lowercase();
        let score = model_version_score(&lower);
        let key = match classify_tier(&lower) {
            ModelTier::Hydrogen => "hydrogen",
            ModelTier::Flash => "flash",
            ModelTier::FlashLite => "flash_lite",
            ModelTier::ProNeon => "pro_neon",
            ModelTier::Other => "other",
        };
        by_tier.entry(key).or_default().push((score, clean));
    }

    for list in by_tier.values_mut() {
        list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    }

    let take_tier = |tier: &str, count: usize| -> Vec<String> {
        by_tier
            .get(tier)
            .map(|v| v.iter().take(count).map(|(_, n)| n.clone()).collect())
            .unwrap_or_default()
    };

    // Interleave across distinct tiers so transient 503 or free-tier 429 always fails over fast
    let mut ordered = Vec::new();
    let plan: &[(&str, usize)] = match task {
        AiTaskKind::DeepAnalysis => &[
            ("hydrogen", 1),
            ("pro_neon", 1),
            ("flash", 2),
            ("flash_lite", 2),
            ("pro_neon", 2),
            ("flash", 4),
            ("other", 2),
        ],
        AiTaskKind::FastStructured => &[
            ("hydrogen", 1),
            ("flash", 2),
            ("flash_lite", 2),
            ("pro_neon", 1),
            ("flash", 4),
            ("other", 2),
        ],
    };

    for &(tier, count) in plan {
        for m in take_tier(tier, count) {
            if !ordered.contains(&m) {
                ordered.push(m);
            }
        }
    }

    ordered
}

fn static_fallback_candidates(task: AiTaskKind) -> Vec<String> {
    match task {
        AiTaskKind::DeepAnalysis => vec![
            "gemini-4-hydrogen".into(),
            "gemini-flash-latest".into(),
            "gemini-3.8-flash".into(),
            "gemini-flash-lite-latest".into(),
            "gemini-3.5-flash-lite".into(),
            "gemini-4-neon".into(),
            "gemini-pro-latest".into(),
        ],
        AiTaskKind::FastStructured => vec![
            "gemini-4-hydrogen".into(),
            "gemini-flash-latest".into(),
            "gemini-flash-lite-latest".into(),
            "gemini-3.5-flash-lite".into(),
            "gemini-3.8-flash".into(),
            "gemini-3.1-flash-lite".into(),
        ],
    }
}

/// Query Google's live `/v1beta/models` endpoint (with 6-hour in-memory cache per API key).
pub async fn discover_available_models(
    http: &reqwest::Client,
    cache: &Arc<RwLock<Option<GeminiModelCache>>>,
    api_key: &str,
    force_refresh: bool,
) -> (Vec<String>, HashMap<String, Instant>) {
    let key_hash = sha256_hex(api_key);
    if !force_refresh {
        let guard = cache.read().await;
        if let Some(ref entry) = *guard
            && entry.key_hash == key_hash
            && entry.fetched_at.elapsed() < MODEL_CACHE_TTL
        {
            return (entry.available_models.clone(), entry.cooldowns.clone());
        }
    }

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100&key={api_key}"
    );
    let mut discovered = Vec::new();

    if let Ok(resp) = http.get(&url).timeout(Duration::from_secs(12)).send().await
        && resp.status().is_success()
        && let Ok(val) = resp.json::<serde_json::Value>().await
        && let Some(arr) = val["models"].as_array()
    {
        for item in arr {
            let supports_gen = item["supportedGenerationMethods"]
                .as_array()
                .is_some_and(|methods| {
                    methods
                        .iter()
                        .any(|m| m.as_str() == Some("generateContent"))
                });
            if supports_gen
                && let Some(raw_name) = item["name"].as_str()
            {
                let clean = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                if is_eligible_text_model(clean) {
                    discovered.push(clean.to_string());
                }
            }
        }
    }

    let mut guard = cache.write().await;
    let existing_cooldowns = guard
        .as_ref()
        .filter(|e| e.key_hash == key_hash && !force_refresh)
        .map(|e| e.cooldowns.clone())
        .unwrap_or_default();

    if !discovered.is_empty() {
        *guard = Some(GeminiModelCache {
            key_hash,
            fetched_at: Instant::now(),
            available_models: discovered.clone(),
            cooldowns: existing_cooldowns.clone(),
        });
    }

    (discovered, existing_cooldowns)
}

async fn mark_model_cooldown(
    cache: &Arc<RwLock<Option<GeminiModelCache>>>,
    api_key: &str,
    model: &str,
    duration: Duration,
) {
    let key_hash = sha256_hex(api_key);
    let until = Instant::now() + duration;
    let mut guard = cache.write().await;
    if let Some(ref mut entry) = *guard
        && entry.key_hash == key_hash
    {
        entry.cooldowns.insert(model.to_string(), until);
    } else {
        let mut cooldowns = HashMap::new();
        cooldowns.insert(model.to_string(), until);
        *guard = Some(GeminiModelCache {
            key_hash,
            fetched_at: Instant::now(),
            available_models: Vec::new(),
            cooldowns,
        });
    }
}

fn filter_cooled_down(candidates: Vec<String>, cooldowns: &HashMap<String, Instant>) -> Vec<String> {
    let now = Instant::now();
    let mut active = Vec::new();
    let mut cooling = Vec::new();
    for m in candidates {
        if cooldowns.get(&m).is_some_and(|&until| until > now) {
            cooling.push(m);
        } else {
            active.push(m);
        }
    }
    // Try active models first; only fall back to cooling models if nothing else is left
    active.extend(cooling);
    active
}

pub async fn get_gemini_status_internal(
    pool: &SqlitePool,
    config: &AppConfig,
    http: &reqwest::Client,
    cache: &Arc<RwLock<Option<GeminiModelCache>>>,
    force_refresh: bool,
) -> AppResult<GeminiStatus> {
    let (api_key, source) = resolve_gemini_key(pool, config).await?;
    let Some(key) = api_key else {
        return Ok(GeminiStatus {
            enabled: false,
            mode: "auto".to_string(),
            source,
            analysis_model: None,
            fast_model: None,
            available_count: 0,
            available_models: Vec::new(),
        });
    };

    if let Some(ref ov) = config.gemini_model_override {
        return Ok(GeminiStatus {
            enabled: true,
            mode: "override".to_string(),
            source,
            analysis_model: Some(ov.clone()),
            fast_model: Some(ov.clone()),
            available_count: 1,
            available_models: vec![ov.clone()],
        });
    }

    let (available, cooldowns) = discover_available_models(http, cache, &key, force_refresh).await;
    let analysis_ranked = filter_cooled_down(
        if available.is_empty() {
            static_fallback_candidates(AiTaskKind::DeepAnalysis)
        } else {
            rank_models_for_task(&available, AiTaskKind::DeepAnalysis)
        },
        &cooldowns,
    );
    let fast_ranked = filter_cooled_down(
        if available.is_empty() {
            static_fallback_candidates(AiTaskKind::FastStructured)
        } else {
            rank_models_for_task(&available, AiTaskKind::FastStructured)
        },
        &cooldowns,
    );

    Ok(GeminiStatus {
        enabled: true,
        mode: "auto".to_string(),
        source,
        analysis_model: analysis_ranked.first().cloned(),
        fast_model: fast_ranked.first().cloned(),
        available_count: available.len(),
        available_models: analysis_ranked.into_iter().take(12).collect(),
    })
}

/// Calls Gemini using tier-diversified auto-selected candidates for `task`, automatically failing
/// over across tiers on 403/404/429/503/timeouts and recording temporary cooldowns.
pub(crate) async fn call_gemini_auto(
    http: &reqwest::Client,
    cache: &Arc<RwLock<Option<GeminiModelCache>>>,
    config: &AppConfig,
    api_key: &str,
    task: AiTaskKind,
    system_prompt: &str,
    user_prompt: &str,
) -> AppResult<(String, String)> {
    let candidates: Vec<String> = if let Some(ref ov) = config.gemini_model_override {
        vec![ov.clone()]
    } else {
        let (available, cooldowns) = discover_available_models(http, cache, api_key, false).await;
        let mut ranked = if available.is_empty() {
            Vec::new()
        } else {
            rank_models_for_task(&available, task)
        };
        for fb in static_fallback_candidates(task) {
            if !ranked.contains(&fb) {
                ranked.push(fb);
            }
        }
        filter_cooled_down(ranked, &cooldowns)
            .into_iter()
            .take(8)
            .collect()
    };

    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": user_prompt }]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json"
        }
    });

    let mut attempts_summary: Vec<String> = Vec::new();

    for model in &candidates {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
        );
        let resp = match http
            .post(&url)
            .timeout(PER_CANDIDATE_TIMEOUT)
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(model = %model, error = %e, "Gemini candidate timed out or network failed; falling over");
                mark_model_cooldown(cache, api_key, model, Duration::from_secs(180)).await;
                attempts_summary.push(format!("{model} (timeout/net)"));
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            let err_text = resp.text().await.unwrap_or_default();
            tracing::warn!(model = %model, %status, "Gemini candidate failed; trying next tier fallback");
            attempts_summary.push(format!("{model} ({})", status.as_u16()));

            let cooldown = match status.as_u16() {
                403 | 404 => Duration::from_secs(6 * 60 * 60),
                429 => Duration::from_secs(30 * 60),
                500 | 503 => Duration::from_secs(180),
                400 => Duration::from_secs(60 * 60),
                _ => {
                    let snippet: String = err_text.chars().take(200).collect();
                    return Err(AppError::BadRequest(format!(
                        "Gemini model {model} failed ({status}): {snippet}"
                    )));
                }
            };
            mark_model_cooldown(cache, api_key, model, cooldown).await;
            continue;
        }

        let val: serde_json::Value = resp.json().await.map_err(|e| {
            AppError::Internal(anyhow::anyhow!("Invalid Gemini JSON response: {e}"))
        })?;

        if let Some(text) = val["candidates"][0]["content"]["parts"][0]["text"].as_str() {
            tracing::info!(model = %model, "Gemini request succeeded");
            return Ok((text.to_string(), model.clone()));
        }

        attempts_summary.push(format!("{model} (empty)"));
    }

    Err(AppError::BadRequest(format!(
        "All auto-selected Gemini candidates failed across tiers: {}",
        attempts_summary.join(", ")
    )))
}

/// Converts an OpenAI-style JSON Schema into Gemini `v1beta.Schema`:
/// - Uppercases `type` (`OBJECT`, `STRING`, `INTEGER`, `NUMBER`, `BOOLEAN`, `ARRAY`)
/// - Drops `enum` unless `type == "STRING"` with string elements (Gemini rejects non-string enums with HTTP 400)
/// - Returns `None` for an `OBJECT` with empty `properties` (Gemini rejects empty `OBJECT` parameters with HTTP 400)
pub(crate) fn to_gemini_schema(schema: &serde_json::Value) -> Option<serde_json::Value> {
    let obj = schema.as_object()?;
    let raw_type = obj
        .get("type")
        .and_then(|t| t.as_str())
        .unwrap_or("object")
        .to_ascii_uppercase();

    let mut out = serde_json::Map::new();
    out.insert("type".to_string(), json!(raw_type));

    if let Some(desc) = obj.get("description").and_then(|d| d.as_str()) {
        out.insert("description".to_string(), json!(desc));
    }

    match raw_type.as_str() {
        "OBJECT" => {
            let props_in = obj.get("properties").and_then(|p| p.as_object());
            let mut props_out = serde_json::Map::new();
            if let Some(p_map) = props_in {
                for (k, v) in p_map {
                    if let Some(conv) = to_gemini_schema(v) {
                        props_out.insert(k.clone(), conv);
                    }
                }
            }
            if props_out.is_empty() {
                return None;
            }
            out.insert("properties".to_string(), serde_json::Value::Object(props_out));
            if let Some(req) = obj.get("required").and_then(|r| r.as_array()) {
                let req_strs: Vec<serde_json::Value> = req
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| json!(s)))
                    .collect();
                if !req_strs.is_empty() {
                    out.insert("required".to_string(), serde_json::Value::Array(req_strs));
                }
            }
        }
        "ARRAY" => {
            if let Some(items) = obj.get("items").and_then(to_gemini_schema) {
                out.insert("items".to_string(), items);
            }
        }
        "STRING" => {
            if let Some(en) = obj.get("enum").and_then(|e| e.as_array()) {
                let str_vals: Vec<serde_json::Value> = en
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| json!(s)))
                    .collect();
                if !str_vals.is_empty() {
                    out.insert("enum".to_string(), serde_json::Value::Array(str_vals));
                }
            }
        }
        _ => {}
    }

    Some(serde_json::Value::Object(out))
}

pub(crate) fn build_gemini_declarations(tools: &[LlmToolDefinition]) -> Vec<serde_json::Value> {
    tools
        .iter()
        .map(|t| {
            let mut decl = serde_json::Map::new();
            decl.insert("name".to_string(), json!(t.name));
            decl.insert("description".to_string(), json!(t.description));
            if let Some(params) = to_gemini_schema(&t.parameters) {
                decl.insert("parameters".to_string(), params);
            }
            serde_json::Value::Object(decl)
        })
        .collect()
}

fn push_gemini_turn(
    contents: &mut Vec<serde_json::Value>,
    role: &str,
    mut parts: Vec<serde_json::Value>,
) {
    if parts.is_empty() {
        return;
    }
    if let Some(last) = contents.last_mut()
        && last["role"].as_str() == Some(role)
        && let Some(existing_parts) = last["parts"].as_array_mut()
    {
        existing_parts.append(&mut parts);
        return;
    }
    contents.push(json!({
        "role": role,
        "parts": parts
    }));
}

/// Converts unified `LlmMessage` history into Gemini `contents` with `functionCall` and `functionResponse` parts.
/// Preserves verbatim Gemini `parts` (including `thoughtSignature` & `thought` parts) and merges consecutive same-role turns.
pub(crate) fn build_gemini_contents(messages: &[LlmMessage]) -> Vec<serde_json::Value> {
    let mut contents: Vec<serde_json::Value> = Vec::new();
    let mut idx = 0;

    while idx < messages.len() {
        match &messages[idx] {
            LlmMessage::User(text) => {
                push_gemini_turn(&mut contents, "user", vec![json!({ "text": text })]);
                idx += 1;
            }
            LlmMessage::Assistant {
                text,
                tool_calls,
                raw_gemini_parts,
            } => {
                let parts = if let Some(raw_parts) = raw_gemini_parts
                    && !raw_parts.is_empty()
                {
                    raw_parts.clone()
                } else {
                    let mut built = Vec::new();
                    if let Some(t) = text
                        && !t.trim().is_empty()
                    {
                        built.push(json!({ "text": t }));
                    }
                    for tc in tool_calls {
                        built.push(json!({
                            "functionCall": {
                                "name": tc.name,
                                "args": tc.arguments
                            }
                        }));
                    }
                    built
                };
                push_gemini_turn(&mut contents, "model", parts);
                idx += 1;
            }
            LlmMessage::ToolResult { .. } => {
                // Gemini expects consecutive tool responses grouped in a single user turn
                let mut parts = Vec::new();
                while idx < messages.len() {
                    if let LlmMessage::ToolResult {
                        tool_call_id,
                        tool_name,
                        content,
                    } = &messages[idx]
                    {
                        let response_obj = if content.is_object() {
                            content.clone()
                        } else {
                            json!({ "result": content })
                        };
                        let mut fr = serde_json::Map::new();
                        fr.insert("name".to_string(), json!(tool_name));
                        fr.insert("response".to_string(), response_obj);
                        if !tool_call_id.starts_with("gemini_call_") && !tool_call_id.is_empty() {
                            fr.insert("id".to_string(), json!(tool_call_id));
                        }
                        parts.push(json!({
                            "functionResponse": serde_json::Value::Object(fr)
                        }));
                        idx += 1;
                    } else {
                        break;
                    }
                }
                push_gemini_turn(&mut contents, "user", parts);
            }
        }
    }

    contents
}

/// Parses a Gemini `generateContent` response containing text and/or `functionCall` parts.
/// Excludes internal `thought: true` parts from visible answer text while preserving all raw parts for replay.
pub(crate) fn parse_gemini_turn_response(val: &serde_json::Value) -> LlmTurnResult {
    let mut text_parts: Vec<String> = Vec::new();
    let mut tool_calls: Vec<LlmToolCall> = Vec::new();
    let mut raw_parts_out: Option<Vec<serde_json::Value>> = None;

    if let Some(parts) = val["candidates"][0]["content"]["parts"].as_array() {
        raw_parts_out = Some(parts.clone());
        for (idx, part) in parts.iter().enumerate() {
            let is_thought = part["thought"].as_bool().unwrap_or(false);
            if !is_thought
                && let Some(t) = part["text"].as_str()
                && !t.trim().is_empty()
            {
                text_parts.push(t.to_string());
            }
            if let Some(fc) = part.get("functionCall").and_then(|v| v.as_object())
                && let Some(name) = fc.get("name").and_then(|v| v.as_str())
            {
                let id = fc
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("gemini_call_{idx}"));
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                tool_calls.push(LlmToolCall {
                    id,
                    name: name.to_string(),
                    arguments: args,
                });
            }
        }
    }

    let text = if text_parts.is_empty() {
        None
    } else {
        Some(text_parts.join("\n").trim().to_string())
    };
    LlmTurnResult {
        text,
        tool_calls,
        raw_gemini_parts: raw_parts_out,
    }
}

/// Calls Gemini with native tool declarations (`functionDeclarations`) and automatic tier failover.
pub(crate) async fn call_gemini_chat_with_tools(
    http: &reqwest::Client,
    cache: &Arc<RwLock<Option<GeminiModelCache>>>,
    config: &AppConfig,
    api_key: &str,
    system_prompt: &str,
    messages: &[LlmMessage],
    tools: &[LlmToolDefinition],
) -> AppResult<(LlmTurnResult, String)> {
    let candidates: Vec<String> = if let Some(ref ov) = config.gemini_model_override {
        vec![ov.clone()]
    } else {
        let (available, cooldowns) = discover_available_models(http, cache, api_key, false).await;
        let mut ranked = if available.is_empty() {
            Vec::new()
        } else {
            rank_models_for_task(&available, AiTaskKind::DeepAnalysis)
        };
        for fb in static_fallback_candidates(AiTaskKind::DeepAnalysis) {
            if !ranked.contains(&fb) {
                ranked.push(fb);
            }
        }
        filter_cooled_down(ranked, &cooldowns)
            .into_iter()
            .take(8)
            .collect()
    };

    let mut body_obj = serde_json::Map::new();
    body_obj.insert(
        "systemInstruction".to_string(),
        json!({ "parts": [{ "text": system_prompt }] }),
    );
    body_obj.insert("contents".to_string(), json!(build_gemini_contents(messages)));
    if !tools.is_empty() {
        let declarations = build_gemini_declarations(tools);
        body_obj.insert(
            "tools".to_string(),
            json!([{ "functionDeclarations": declarations }]),
        );
    }
    body_obj.insert("generationConfig".to_string(), json!({ "temperature": 0.15 }));
    let body = serde_json::Value::Object(body_obj);

    let mut attempts_summary: Vec<String> = Vec::new();
    let mut last_error_detail: Option<String> = None;

    for model in &candidates {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
        );
        let resp = match http
            .post(&url)
            .timeout(Duration::from_secs(28))
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(model = %model, error = %e, "Gemini tool-call candidate failed; falling over");
                mark_model_cooldown(cache, api_key, model, Duration::from_secs(180)).await;
                attempts_summary.push(format!("{model} (timeout/net)"));
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            let err_text = resp.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&err_text)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(ToString::to_string))
                .unwrap_or_else(|| err_text.chars().take(240).collect());
            tracing::warn!(
                model = %model,
                %status,
                detail = %detail,
                "Gemini tool-call candidate rejected; trying next tier"
            );
            last_error_detail = Some(detail);
            attempts_summary.push(format!("{model} ({})", status.as_u16()));
            let cooldown = match status.as_u16() {
                403 | 404 => Duration::from_secs(6 * 60 * 60),
                429 => Duration::from_secs(30 * 60),
                500 | 503 => Duration::from_secs(180),
                400 => Duration::from_secs(15),
                _ => {
                    let snippet: String = err_text.chars().take(200).collect();
                    return Err(AppError::BadRequest(format!(
                        "Gemini model {model} failed ({status}): {snippet}"
                    )));
                }
            };
            mark_model_cooldown(cache, api_key, model, cooldown).await;
            continue;
        }

        let val: serde_json::Value = resp.json().await.map_err(|e| {
            AppError::Internal(anyhow::anyhow!("Invalid Gemini JSON response: {e}"))
        })?;
        let turn = parse_gemini_turn_response(&val);
        if turn.text.is_some() || !turn.tool_calls.is_empty() {
            tracing::info!(model = %model, tool_calls = turn.tool_calls.len(), "Gemini assistant turn succeeded");
            return Ok((turn, model.clone()));
        }

        attempts_summary.push(format!("{model} (empty)"));
    }

    let detail_suffix = last_error_detail
        .map(|d| format!(" — last error: {d}"))
        .unwrap_or_default();
    Err(AppError::BadRequest(format!(
        "All auto-selected Gemini candidates failed across tiers: {}{}",
        attempts_summary.join(", "),
        detail_suffix
    )))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_model_ranking_diversifies_tiers_and_filters_specialized() {
        let models: Vec<String> = [
            "models/text-embedding-004",
            "models/gemini-2.5-flash-tts",
            "models/gemini-nano-banana-3",
            "models/gemini-2.5-pro",
            "models/gemini-3.1-pro-preview",
            "models/gemini-pro-latest",
            "models/gemini-3.5-flash-lite",
            "models/gemini-flash-lite-latest",
            "models/gemini-3.8-flash",
            "models/gemini-4-hydrogen",
            "models/gemini-4-neon",
            "models/gemini-flash-latest",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let fast = rank_models_for_task(&models, AiTaskKind::FastStructured);
        assert!(!fast
            .iter()
            .any(|m| m.contains("tts") || m.contains("nano-banana") || m.contains("embedding")));
        assert_eq!(fast[0], "gemini-4-hydrogen");
        assert_eq!(fast[1], "gemini-flash-latest");
        assert_eq!(fast[2], "gemini-3.8-flash");
        assert_eq!(fast[3], "gemini-flash-lite-latest");

        // DeepAnalysis must diversify across tiers within top 6 so free-tier 429 on Pro/Neon
        // immediately falls through to Hydrogen, Flash, and Flash-Lite!
        let deep = rank_models_for_task(&models, AiTaskKind::DeepAnalysis);
        assert_eq!(deep[0], "gemini-4-hydrogen");
        assert_eq!(deep[1], "gemini-4-neon");
        assert_eq!(deep[2], "gemini-flash-latest");
        assert!(deep[..6].contains(&"gemini-flash-lite-latest".to_string()));
    }

    #[test]
    fn test_gemini_declarations_sanitize_empty_objects_and_integer_enums() {
        let tools = crate::services::ai::tools::tool_definitions();
        let decls = build_gemini_declarations(&tools);
        assert_eq!(decls.len(), tools.len());

        // Zero-arg tools must omit `parameters` entirely (Gemini rejects empty OBJECT properties)
        let mortgages = decls
            .iter()
            .find(|d| d["name"] == "get_mortgages")
            .expect("get_mortgages");
        assert!(mortgages.get("parameters").is_none());

        let rules = decls
            .iter()
            .find(|d| d["name"] == "get_rules_and_budgets")
            .expect("get_rules_and_budgets");
        assert!(rules.get("parameters").is_none());

        // Every schema type must be uppercase and no non-STRING property may carry `enum`
        fn assert_valid_schema(val: &serde_json::Value) {
            let t = val["type"].as_str().expect("schema type");
            assert_eq!(t, t.to_ascii_uppercase());
            if let Some(en) = val.get("enum") {
                assert_eq!(t, "STRING");
                for item in en.as_array().expect("enum array") {
                    assert!(item.is_string());
                }
            }
            if let Some(props) = val.get("properties").and_then(|p| p.as_object()) {
                assert!(!props.is_empty());
                for (_, prop_schema) in props {
                    assert_valid_schema(prop_schema);
                }
            }
        }
        for d in &decls {
            if let Some(params) = d.get("parameters") {
                assert_valid_schema(params);
            }
        }
    }

    #[test]
    fn test_gemini_preserves_thought_signature_and_filters_thought_text() {
        let resp = json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        { "thought": true, "text": "Internal reasoning step..." },
                        {
                            "functionCall": { "name": "get_mortgages", "args": {} },
                            "thoughtSignature": "sig_xyz_123"
                        }
                    ]
                }
            }]
        });

        let turn = parse_gemini_turn_response(&resp);
        assert!(turn.text.is_none());
        assert_eq!(turn.tool_calls.len(), 1);
        assert_eq!(turn.tool_calls[0].name, "get_mortgages");
        assert!(turn.raw_gemini_parts.is_some());

        let msgs = vec![
            LlmMessage::User("What is my mortgage APR?".into()),
            LlmMessage::Assistant {
                text: turn.text,
                tool_calls: turn.tool_calls,
                raw_gemini_parts: turn.raw_gemini_parts,
            },
            LlmMessage::ToolResult {
                tool_call_id: "gemini_call_1".into(),
                tool_name: "get_mortgages".into(),
                content: json!({ "statement_count": 1 }),
            },
            LlmMessage::User("Summarize now".into()),
        ];

        let contents = build_gemini_contents(&msgs);
        // Consecutive ToolResult (user) + User should merge into one user turn -> 3 alternating turns!
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[0]["role"], "user");
        assert_eq!(contents[1]["role"], "model");
        assert_eq!(contents[1]["parts"][1]["thoughtSignature"], "sig_xyz_123");
        assert_eq!(contents[2]["role"], "user");
        assert_eq!(contents[2]["parts"].as_array().unwrap().len(), 2);
        assert!(contents[2]["parts"][0]["functionResponse"].get("id").is_none());
    }
}
