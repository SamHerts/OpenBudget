use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::StreamExt;

use crate::api::OverviewQuery;
use crate::auth::AuthUser;
use crate::db;
use crate::db::models::DocumentRecord;
use crate::error::{AppError, AppResult};
use crate::services::ai::assistant::{run_ai_chat, AiChatRequest, AiChatResponse, AiStreamEvent};
use crate::services::ai::provider::{
    get_ai_status, is_local_network_url, resolve_ai_config, AiProviderKind, AiStatus,
};
use crate::services::ai::tasks::{
    assist_parse_document_text, generate_monthly_insights, suggest_categories_for_uncategorized,
    CategorySuggestion, MonthlyAiInsights,
};
use crate::services::ingestion::enrich_parsed_document;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/status", get(ai_status))
        .route("/refresh-models", post(refresh_models))
        .route("/config", post(update_ai_config))
        .route("/chat", post(ai_chat))
        .route("/chat/stream", post(ai_chat_stream))
        .route("/insights", post(monthly_insights))
        .route("/suggest-categories", post(suggest_categories))
        .route("/assist-parse/{doc_id}", post(assist_parse_document))
}

async fn ai_status(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<AiStatus>> {
    let status = get_ai_status(&state, false).await?;
    Ok(Json(status))
}

async fn refresh_models(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<AiStatus>> {
    let status = get_ai_status(&state, true).await?;
    Ok(Json(status))
}

#[derive(Deserialize)]
struct UpdateAiConfigRequest {
    provider: Option<String>,
    api_key: Option<String>,
    openai_base_url: Option<String>,
    openai_api_key: Option<String>,
    openai_model: Option<String>,
}

async fn update_ai_config(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<UpdateAiConfigRequest>,
) -> AppResult<Json<AiStatus>> {
    if let Some(ref prov) = req.provider {
        let parsed = AiProviderKind::parse(Some(prov)).ok_or_else(|| {
            AppError::BadRequest(format!(
                "Invalid AI provider '{prov}'. Expected disabled, gemini, or openai_compatible."
            ))
        })?;
        db::set_setting(&state.pool, "ai_provider", parsed.as_str()).await?;
    }

    if let Some(key) = req.api_key {
        let trimmed = key.trim();
        db::set_setting(&state.pool, "gemini_api_key", trimmed).await?;
        // Invalidate cached Gemini model list when key changes
        *state.gemini_cache.write().await = None;
        // Preserve legacy behavior: saving a Gemini key without explicit provider activates Gemini
        if req.provider.is_none() {
            let next_prov = if trimmed.is_empty() {
                "disabled"
            } else {
                "gemini"
            };
            db::set_setting(&state.pool, "ai_provider", next_prov).await?;
        }
    }

    if let Some(url) = req.openai_base_url {
        db::set_setting(&state.pool, "openai_base_url", url.trim()).await?;
    }

    if let Some(key) = req.openai_api_key {
        db::set_setting(&state.pool, "openai_api_key", key.trim()).await?;
    }

    if let Some(model) = req.openai_model {
        db::set_setting(&state.pool, "openai_model", model.trim()).await?;
    }

    let status = get_ai_status(&state, true).await?;
    Ok(Json(status))
}

async fn ai_chat(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<AiChatRequest>,
) -> AppResult<Json<AiChatResponse>> {
    let resp = run_ai_chat(&state, req, None).await?;
    Ok(Json(resp))
}

async fn ai_chat_stream(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<AiChatRequest>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let (tx, rx) = mpsc::channel::<AiStreamEvent>(32);

    tokio::spawn(async move {
        let res = run_ai_chat(&state, req, Some(tx.clone())).await;
        if let Err(err) = res {
            let _ = tx
                .send(AiStreamEvent::Error {
                    message: err.to_string(),
                })
                .await;
        }
    });

    let stream = ReceiverStream::new(rx).map(|evt| {
        let payload = serde_json::to_string(&evt)
            .unwrap_or_else(|_| r#"{"type":"error","message":"Serialization failure"}"#.into());
        Ok(Event::default().data(payload))
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(10))
            .text("keep-alive"),
    )
}

async fn monthly_insights(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<OverviewQuery>,
) -> AppResult<Json<MonthlyAiInsights>> {
    let req = q.into_request()?;
    let insights = generate_monthly_insights(&state, &req).await?;
    Ok(Json(insights))
}

async fn suggest_categories(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<Vec<CategorySuggestion>>> {
    let suggestions = suggest_categories_for_uncategorized(&state).await?;
    Ok(Json(suggestions))
}

async fn assist_parse_document(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(doc_id): Path<String>,
) -> AppResult<Json<DocumentRecord>> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&doc_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;

    let resolved = resolve_ai_config(&state.pool, &state.config).await?;
    let is_local_inference = resolved.provider == AiProviderKind::OpenaiCompatible
        && resolved
            .openai_base_url
            .as_deref()
            .is_some_and(is_local_network_url);

    // Privacy guardrail: never transmit raw W-2 or Form 1040 text to external cloud AI
    let fn_lower = doc.original_filename.to_lowercase();
    if !is_local_inference
        && (doc.document_kind == "w2"
            || doc.document_kind == "tax_return"
            || fn_lower.contains("w2")
            || fn_lower.contains("w-2")
            || fn_lower.contains("1040")
            || fn_lower.contains("tax return"))
    {
        return Err(AppError::Forbidden(
            "Tax documents (W-2 and Form 1040) are restricted to local deterministic parsing (or a private-network local OpenAI-compatible server) and cannot be sent to external cloud AI."
                .to_string(),
        ));
    }

    let extracted = doc.extracted_text.as_deref().ok_or_else(|| {
        AppError::BadRequest("No text extracted from this document to analyze".to_string())
    })?;

    let mut parsed = assist_parse_document_text(&state, extracted).await?;
    enrich_parsed_document(&state.pool, &mut parsed, doc.account_id.as_deref(), None).await?;

    let staged_json =
        serde_json::to_string(&parsed).map_err(|e| AppError::Internal(e.into()))?;
    let warnings_json =
        serde_json::to_string(&parsed.warnings).map_err(|e| AppError::Internal(e.into()))?;

    sqlx::query(
        r#"
        UPDATE documents
        SET document_kind = ?1, parser_used = ?2, status = 'staged',
            staged_payload_json = ?3, warnings_json = ?4, statement_date = ?5
        WHERE id = ?6
        "#,
    )
    .bind(&parsed.document_kind)
    .bind(&parsed.parser_used)
    .bind(&staged_json)
    .bind(&warnings_json)
    .bind(&parsed.statement_date)
    .bind(&doc_id)
    .execute(&state.pool)
    .await?;

    let updated = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&doc_id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(updated))
}
