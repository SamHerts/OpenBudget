use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqlitePool;

use crate::config::AppConfig;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::services::ai::gemini::{
    call_gemini_auto, call_gemini_chat_with_tools, get_gemini_status_internal, resolve_gemini_key,
    AiTaskKind,
};
use crate::services::ai::openai_compat::{
    call_openai_chat_with_tools, call_openai_json, discover_openai_models, normalize_base_url,
};
use crate::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    Disabled,
    Gemini,
    OpenaiCompatible,
}

impl AiProviderKind {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("disabled") | Some("none") | Some("off") => Some(Self::Disabled),
            Some("gemini") | Some("google") => Some(Self::Gemini),
            Some("openai_compatible") | Some("openai") | Some("local") | Some("ollama") => {
                Some(Self::OpenaiCompatible)
            }
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Gemini => "gemini",
            Self::OpenaiCompatible => "openai_compatible",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AiStatus {
    pub enabled: bool,
    pub provider: AiProviderKind,
    pub mode: String,   // "auto" or "override"
    pub source: String, // "settings", "env", "disabled"
    pub analysis_model: Option<String>,
    pub fast_model: Option<String>,
    pub available_count: usize,
    pub available_models: Vec<String>,
    pub openai_base_url: Option<String>,
    pub openai_model: Option<String>,
    pub openai_has_api_key: bool,
    pub gemini_configured: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedAiConfig {
    pub provider: AiProviderKind,
    pub source: String,
    pub gemini_api_key: Option<String>,
    pub openai_base_url: Option<String>,
    pub openai_api_key: Option<String>,
    pub openai_model: Option<String>,
}

/// Definition of a read-only tool exposed to either OpenAI-compatible or Gemini models.
#[derive(Debug, Clone, Serialize)]
pub struct LlmToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone)]
pub enum LlmMessage {
    User(String),
    Assistant {
        text: Option<String>,
        tool_calls: Vec<LlmToolCall>,
        /// Verbatim Gemini `parts` (preserves `thoughtSignature` & `thought` parts across tool rounds)
        raw_gemini_parts: Option<Vec<Value>>,
    },
    ToolResult {
        tool_call_id: String,
        tool_name: String,
        content: Value,
    },
}

#[derive(Debug, Clone)]
pub struct LlmTurnResult {
    pub text: Option<String>,
    pub tool_calls: Vec<LlmToolCall>,
    pub raw_gemini_parts: Option<Vec<Value>>,
}

pub async fn resolve_ai_config(
    pool: &SqlitePool,
    config: &AppConfig,
) -> AppResult<ResolvedAiConfig> {
    let db_provider_raw = db::get_setting(pool, "ai_provider")
        .await?
        .filter(|s| !s.trim().is_empty());
    let (gemini_api_key, gemini_source) = resolve_gemini_key(pool, config).await?;

    let db_openai_url = db::get_setting(pool, "openai_base_url")
        .await?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let db_openai_key = db::get_setting(pool, "openai_api_key")
        .await?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let db_openai_model = db::get_setting(pool, "openai_model")
        .await?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));

    let (openai_base_url, openai_source) = if let Some(url) = db_openai_url {
        (Some(normalize_base_url(&url)), "settings".to_string())
    } else if let Some(ref url) = config.openai_base_url {
        (Some(normalize_base_url(url)), "env".to_string())
    } else {
        (None, "disabled".to_string())
    };

    let openai_api_key = db_openai_key.or_else(|| config.openai_api_key.clone());
    let openai_model = db_openai_model.or_else(|| config.openai_model.clone());

    let explicit_provider = AiProviderKind::parse(db_provider_raw.as_deref())
        .or_else(|| AiProviderKind::parse(config.ai_provider.as_deref()));

    let (provider, source) = match explicit_provider {
        Some(AiProviderKind::Disabled) => (AiProviderKind::Disabled, "disabled".to_string()),
        Some(AiProviderKind::OpenaiCompatible) => {
            if openai_base_url.is_some() {
                (AiProviderKind::OpenaiCompatible, openai_source)
            } else {
                (AiProviderKind::Disabled, "disabled".to_string())
            }
        }
        Some(AiProviderKind::Gemini) => {
            if gemini_api_key.is_some() {
                (AiProviderKind::Gemini, gemini_source)
            } else {
                (AiProviderKind::Disabled, "disabled".to_string())
            }
        }
        None => {
            // Auto-detect: prefer OpenAI-compatible when configured, else Gemini if key present
            if openai_base_url.is_some() {
                (AiProviderKind::OpenaiCompatible, openai_source)
            } else if gemini_api_key.is_some() {
                (AiProviderKind::Gemini, gemini_source)
            } else {
                (AiProviderKind::Disabled, "disabled".to_string())
            }
        }
    };

    Ok(ResolvedAiConfig {
        provider,
        source,
        gemini_api_key,
        openai_base_url,
        openai_api_key,
        openai_model,
    })
}

/// Checks if a URL points to a loopback or private LAN host (safe for local-only inference).
pub fn is_local_network_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let without_scheme = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
        .unwrap_or(&lower);
    let host_port = without_scheme.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .trim_start_matches('[')
            .split(']')
            .next()
            .unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };

    if host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "0.0.0.0"
        || host == "host.docker.internal"
        || host.ends_with(".local")
        || host.ends_with(".lan")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
    {
        return true;
    }
    if let Some(rest) = host.strip_prefix("172.")
        && let Some(second_octet) = rest.split('.').next().and_then(|s| s.parse::<u8>().ok())
        && (16..=31).contains(&second_octet)
    {
        return true;
    }
    false
}

/// Resolves the OpenAI-compatible `(base_url, model)` target, auto-discovering via `/models` if unset.
async fn resolve_openai_target(
    http: &reqwest::Client,
    resolved: &ResolvedAiConfig,
) -> AppResult<(String, String)> {
    let base_url = resolved.openai_base_url.clone().ok_or_else(|| {
        AppError::BadRequest("OPENAI_BASE_URL is not configured.".to_string())
    })?;
    let model = match &resolved.openai_model {
        Some(m) => m.clone(),
        None => {
            let models =
                discover_openai_models(http, &base_url, resolved.openai_api_key.as_deref()).await;
            models.into_iter().next().ok_or_else(|| {
                AppError::BadRequest(
                    "No OpenAI-compatible model configured or discovered from /models. Specify a model name in Settings."
                        .to_string(),
                )
            })?
        }
    };
    Ok((base_url, model))
}

pub async fn get_ai_status(state: &AppState, force_refresh: bool) -> AppResult<AiStatus> {
    let resolved = resolve_ai_config(&state.pool, &state.config).await?;
    let gemini_configured = resolved.gemini_api_key.is_some();

    match resolved.provider {
        AiProviderKind::Disabled => Ok(AiStatus {
            enabled: false,
            provider: AiProviderKind::Disabled,
            mode: "auto".to_string(),
            source: "disabled".to_string(),
            analysis_model: None,
            fast_model: None,
            available_count: 0,
            available_models: Vec::new(),
            openai_base_url: resolved.openai_base_url,
            openai_model: resolved.openai_model,
            openai_has_api_key: resolved.openai_api_key.is_some(),
            gemini_configured,
        }),
        AiProviderKind::OpenaiCompatible => {
            let base_url = resolved.openai_base_url.clone().unwrap_or_default();
            let discovered = discover_openai_models(
                &state.http_client,
                &base_url,
                resolved.openai_api_key.as_deref(),
            )
            .await;
            let active_model = resolved
                .openai_model
                .clone()
                .or_else(|| discovered.first().cloned());
            let mode = if resolved.openai_model.is_some() {
                "override".to_string()
            } else {
                "auto".to_string()
            };
            Ok(AiStatus {
                enabled: !base_url.is_empty(),
                provider: AiProviderKind::OpenaiCompatible,
                mode,
                source: resolved.source,
                analysis_model: active_model.clone(),
                fast_model: active_model,
                available_count: discovered.len(),
                available_models: discovered,
                openai_base_url: Some(base_url),
                openai_model: resolved.openai_model,
                openai_has_api_key: resolved.openai_api_key.is_some(),
                gemini_configured,
            })
        }
        AiProviderKind::Gemini => {
            let g = get_gemini_status_internal(
                &state.pool,
                &state.config,
                &state.http_client,
                &state.gemini_cache,
                force_refresh,
            )
            .await?;
            Ok(AiStatus {
                enabled: g.enabled,
                provider: if g.enabled {
                    AiProviderKind::Gemini
                } else {
                    AiProviderKind::Disabled
                },
                mode: g.mode,
                source: g.source,
                analysis_model: g.analysis_model,
                fast_model: g.fast_model,
                available_count: g.available_count,
                available_models: g.available_models,
                openai_base_url: resolved.openai_base_url,
                openai_model: resolved.openai_model,
                openai_has_api_key: resolved.openai_api_key.is_some(),
                gemini_configured,
            })
        }
    }
}

/// Routes any structured JSON AI task (insights, category rule suggestions, PDF assist)
/// through the active provider (OpenAI-compatible or Gemini).
pub async fn call_structured_json(
    state: &AppState,
    task: AiTaskKind,
    system_prompt: &str,
    user_prompt: &str,
) -> AppResult<(String, String, AiProviderKind)> {
    let resolved = resolve_ai_config(&state.pool, &state.config).await?;
    match resolved.provider {
        AiProviderKind::Disabled => Err(AppError::BadRequest(
            "AI is not configured. Enable Local OpenAI-Compatible API or Google Gemini in Settings."
                .to_string(),
        )),
        AiProviderKind::OpenaiCompatible => {
            let (base_url, model) = resolve_openai_target(&state.http_client, &resolved).await?;
            let (raw, used) = call_openai_json(
                &state.http_client,
                &base_url,
                resolved.openai_api_key.as_deref(),
                &model,
                system_prompt,
                user_prompt,
            )
            .await?;
            Ok((raw, used, AiProviderKind::OpenaiCompatible))
        }
        AiProviderKind::Gemini => {
            let key = resolved.gemini_api_key.ok_or_else(|| {
                AppError::BadRequest("Gemini API key is not configured.".to_string())
            })?;
            let (raw, used) = call_gemini_auto(
                &state.http_client,
                &state.gemini_cache,
                &state.config,
                &key,
                task,
                system_prompt,
                user_prompt,
            )
            .await?;
            Ok((raw, used, AiProviderKind::Gemini))
        }
    }
}

/// Routes a multi-turn tool-calling assistant step through the active provider.
pub async fn call_chat_with_tools(
    state: &AppState,
    system_prompt: &str,
    messages: &[LlmMessage],
    tools: &[LlmToolDefinition],
) -> AppResult<(LlmTurnResult, String, AiProviderKind)> {
    let resolved = resolve_ai_config(&state.pool, &state.config).await?;
    match resolved.provider {
        AiProviderKind::Disabled => Err(AppError::BadRequest(
            "AI is not configured. Enable Local OpenAI-Compatible API or Google Gemini in Settings."
                .to_string(),
        )),
        AiProviderKind::OpenaiCompatible => {
            let (base_url, model) = resolve_openai_target(&state.http_client, &resolved).await?;
            let (turn, used) = call_openai_chat_with_tools(
                &state.http_client,
                &base_url,
                resolved.openai_api_key.as_deref(),
                &model,
                system_prompt,
                messages,
                tools,
            )
            .await?;
            Ok((turn, used, AiProviderKind::OpenaiCompatible))
        }
        AiProviderKind::Gemini => {
            let key = resolved.gemini_api_key.ok_or_else(|| {
                AppError::BadRequest("Gemini API key is not configured.".to_string())
            })?;
            let (turn, used) = call_gemini_chat_with_tools(
                &state.http_client,
                &state.gemini_cache,
                &state.config,
                &key,
                system_prompt,
                messages,
                tools,
            )
            .await?;
            Ok((turn, used, AiProviderKind::Gemini))
        }
    }
}

/// Extracts clean JSON from a model response that may include markdown code fences or prose wrapper.
pub fn extract_json_payload(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_fence) = trimmed.strip_prefix("```json")
        && let Some(end) = after_fence.rfind("```")
    {
        return after_fence[..end].trim();
    }
    if let Some(after_fence) = trimmed.strip_prefix("```")
        && let Some(end) = after_fence.rfind("```")
    {
        return after_fence[..end].trim();
    }
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        return trimmed;
    }
    // Locate first balanced JSON object or array
    let first_obj = trimmed.find('{');
    let first_arr = trimmed.find('[');
    match (first_obj, first_arr) {
        (Some(o), Some(a)) if a < o => {
            if let Some(end) = trimmed.rfind(']')
                && end > a
            {
                return trimmed[a..=end].trim();
            }
        }
        (Some(o), _) => {
            if let Some(end) = trimmed.rfind('}')
                && end > o
            {
                return trimmed[o..=end].trim();
            }
        }
        (None, Some(a)) => {
            if let Some(end) = trimmed.rfind(']')
                && end > a
            {
                return trimmed[a..=end].trim();
            }
        }
        _ => {}
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_local_network_detection() {
        assert!(is_local_network_url("http://localhost:11434/v1"));
        assert!(is_local_network_url("http://127.0.0.1:8080/v1"));
        assert!(is_local_network_url("http://192.168.1.50:11434/v1"));
        assert!(is_local_network_url("http://10.0.0.12:8000/v1"));
        assert!(is_local_network_url("http://172.18.0.2:11434/v1"));
        assert!(is_local_network_url("http://host.docker.internal:11434/v1"));
        assert!(is_local_network_url("http://ollama.local:11434/v1"));
        assert!(!is_local_network_url("https://api.openai.com/v1"));
        assert!(!is_local_network_url("https://openrouter.ai/api/v1"));
    }

    #[test]
    fn test_extract_json_payload() {
        assert_eq!(
            extract_json_payload("```json\n{\"a\": 1}\n```"),
            "{\"a\": 1}"
        );
        assert_eq!(
            extract_json_payload("Here is the JSON:\n{\"ok\": true}\nHope that helps!"),
            "{\"ok\": true}"
        );
        assert_eq!(extract_json_payload("[1, 2, 3]"), "[1, 2, 3]");
    }
}
