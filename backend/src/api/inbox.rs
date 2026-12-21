use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::AuthUser;
use crate::db::models::DocumentRecord;
use crate::error::{AppError, AppResult};
use crate::services::ingestion::{
    commit_document, ingest_file_bytes, reparse_all_staged, reparse_document, reparse_payload,
    write_reparsed_payload, CommitDocumentRequest, CommitResult, ReparseRequest,
};
use crate::services::statement_activity::{self, ActivityImportReport};
use crate::watcher::scan_inbox_once;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_documents))
        .route("/vault", get(list_vault_documents))
        .route("/upload", post(upload_documents))
        .route("/scan-folder", post(trigger_folder_scan))
        .route("/reparse-all", post(reparse_all_handler))
        .route(
            "/statement-activity",
            get(preview_statement_activity).post(import_statement_activity),
        )
        .route(
            "/{id}",
            get(get_document)
                .patch(update_document)
                .delete(delete_document),
        )
        .route("/{id}/file", get(serve_document_file))
        .route("/{id}/reparse", post(reparse_handler))
        .route("/{id}/reimport", post(reimport_handler))
        .route("/{id}/commit", post(commit_handler))
        .route("/{id}/discard", post(discard_document))
}

#[derive(Deserialize)]
struct ListDocsQuery {
    status: Option<String>,
}

async fn list_documents(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<ListDocsQuery>,
) -> AppResult<Json<Vec<DocumentRecord>>> {
    let rows = sqlx::query_as::<_, DocumentRecord>(
        r#"
        SELECT * FROM documents
        WHERE (?1 IS NULL OR status = ?1)
        ORDER BY CASE status WHEN 'staged' THEN 0 WHEN 'error' THEN 1 ELSE 2 END, created_at DESC
        LIMIT 200
        "#,
    )
    .bind(&q.status)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct DocumentVaultQuery {
    /// Exact status, `all`, or `needs_review` (staged + error).
    status: Option<String>,
    kind: Option<String>,
    account_id: Option<String>,
    year: Option<String>,
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    /// One of: date (default), added, file, type, status, size, account.
    sort: Option<String>,
    /// `asc` or `desc` (default depends on the sort column).
    dir: Option<String>,
}

fn vault_order_by(sort: Option<&str>, dir: Option<&str>) -> String {
    let (col, default_desc) = match sort.unwrap_or("date") {
        "added" => ("d.created_at", true),
        "file" => ("LOWER(d.original_filename)", false),
        "type" => ("d.document_kind", false),
        "status" => ("d.status", false),
        "size" => ("d.file_size_bytes", true),
        "account" => ("LOWER(COALESCE(a.name, ''))", false),
        _ => (
            "COALESCE(d.statement_date, substr(d.created_at, 1, 10))",
            true,
        ),
    };
    let desc = match dir {
        Some("asc") => false,
        Some("desc") => true,
        _ => default_desc,
    };
    format!(
        "{col} {}, d.created_at DESC",
        if desc { "DESC" } else { "ASC" }
    )
}

#[derive(Serialize, sqlx::FromRow)]
struct DocumentVaultItem {
    id: String,
    original_filename: String,
    mime_type: String,
    file_size_bytes: i64,
    sha256: String,
    source: String,
    document_kind: String,
    parser_used: String,
    account_id: Option<String>,
    account_name: Option<String>,
    status: String,
    error_message: Option<String>,
    statement_date: Option<String>,
    committed_at: Option<String>,
    created_at: String,
    has_extracted_text: i64,
    transaction_count: i64,
    balance_snapshot_count: i64,
    paystub_count: i64,
    bill_payment_count: i64,
    mortgage_statement_count: i64,
    investment_statement_count: i64,
    w2_count: i64,
    tax_return_count: i64,
    /// Parsed payload, only populated for documents still awaiting review.
    staged_payload_json: Option<String>,
}

#[derive(Serialize)]
struct DocumentVaultKindStat {
    kind: String,
    count: i64,
    total_bytes: i64,
}

#[derive(Serialize)]
struct DocumentVaultStatusStat {
    status: String,
    count: i64,
}

#[derive(Serialize)]
struct DocumentVaultSummary {
    total_count: i64,
    total_bytes: i64,
    by_kind: Vec<DocumentVaultKindStat>,
    by_status: Vec<DocumentVaultStatusStat>,
    years: Vec<String>,
}

#[derive(Serialize)]
struct DocumentVaultResponse {
    items: Vec<DocumentVaultItem>,
    total: i64,
    summary: DocumentVaultSummary,
}

fn trim_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

async fn list_vault_documents(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<DocumentVaultQuery>,
) -> AppResult<Json<DocumentVaultResponse>> {
    let status = trim_opt(q.status.as_deref()).filter(|s| s != "all");
    let kind = trim_opt(q.kind.as_deref()).filter(|s| s != "all");
    let account_id = trim_opt(q.account_id.as_deref()).filter(|s| s != "all");
    let year = trim_opt(q.year.as_deref()).filter(|s| s != "all");
    let search_like = trim_opt(q.search.as_deref()).map(|s| format!("%{s}%"));
    let limit = q.limit.unwrap_or(200).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);

    let order_by = vault_order_by(q.sort.as_deref(), q.dir.as_deref());
    let items_sql = format!(
        r#"
        SELECT
            d.id,
            d.original_filename,
            d.mime_type,
            d.file_size_bytes,
            d.sha256,
            d.source,
            d.document_kind,
            d.parser_used,
            d.account_id,
            a.name AS account_name,
            d.status,
            d.error_message,
            d.statement_date,
            d.committed_at,
            d.created_at,
            CASE WHEN d.extracted_text IS NOT NULL AND length(trim(d.extracted_text)) > 0 THEN 1 ELSE 0 END AS has_extracted_text,
            (SELECT COUNT(*) FROM transactions t WHERE t.document_id = d.id) AS transaction_count,
            (SELECT COUNT(*) FROM balance_snapshots bs WHERE bs.document_id = d.id) AS balance_snapshot_count,
            (SELECT COUNT(*) FROM paystubs p WHERE p.document_id = d.id) AS paystub_count,
            (SELECT COUNT(*) FROM bill_payments bp WHERE bp.document_id = d.id) AS bill_payment_count,
            (SELECT COUNT(*) FROM mortgage_statements ms WHERE ms.document_id = d.id) AS mortgage_statement_count,
            (SELECT COUNT(*) FROM investment_statements invs WHERE invs.document_id = d.id) AS investment_statement_count,
            (SELECT COUNT(*) FROM w2_forms w WHERE w.document_id = d.id) AS w2_count,
            (SELECT COUNT(*) FROM tax_returns tr WHERE tr.document_id = d.id) AS tax_return_count,
            CASE WHEN d.status IN ('staged', 'error') THEN d.staged_payload_json END AS staged_payload_json
        FROM documents d
        LEFT JOIN accounts a ON a.id = d.account_id
        WHERE (?1 IS NULL OR d.status = ?1 OR (?1 = 'needs_review' AND d.status IN ('staged', 'error')))
          AND (?2 IS NULL OR d.document_kind = ?2)
          AND (?3 IS NULL OR d.account_id = ?3)
          AND (?4 IS NULL OR substr(COALESCE(d.statement_date, d.created_at), 1, 4) = ?4)
          AND (
              ?5 IS NULL
              OR d.original_filename LIKE ?5
              OR d.parser_used LIKE ?5
              OR COALESCE(a.name, '') LIKE ?5
              OR COALESCE(d.extracted_text, '') LIKE ?5
          )
        ORDER BY {order_by}
        LIMIT ?6 OFFSET ?7
        "#
    );
    let items = sqlx::query_as::<_, DocumentVaultItem>(&items_sql)
    .bind(&status)
    .bind(&kind)
    .bind(&account_id)
    .bind(&year)
    .bind(&search_like)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    let (total,): (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(*)
        FROM documents d
        LEFT JOIN accounts a ON a.id = d.account_id
        WHERE (?1 IS NULL OR d.status = ?1 OR (?1 = 'needs_review' AND d.status IN ('staged', 'error')))
          AND (?2 IS NULL OR d.document_kind = ?2)
          AND (?3 IS NULL OR d.account_id = ?3)
          AND (?4 IS NULL OR substr(COALESCE(d.statement_date, d.created_at), 1, 4) = ?4)
          AND (
              ?5 IS NULL
              OR d.original_filename LIKE ?5
              OR d.parser_used LIKE ?5
              OR COALESCE(a.name, '') LIKE ?5
              OR COALESCE(d.extracted_text, '') LIKE ?5
          )
        "#,
    )
    .bind(&status)
    .bind(&kind)
    .bind(&account_id)
    .bind(&year)
    .bind(&search_like)
    .fetch_one(&state.pool)
    .await?;

    let (total_count, total_bytes): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(file_size_bytes), 0) FROM documents",
    )
    .fetch_one(&state.pool)
    .await?;

    let kind_rows: Vec<(String, i64, i64)> = sqlx::query_as(
        r#"
        SELECT document_kind, COUNT(*) AS cnt, COALESCE(SUM(file_size_bytes), 0) AS bytes
        FROM documents
        GROUP BY document_kind
        ORDER BY cnt DESC, document_kind ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let status_rows: Vec<(String, i64)> = sqlx::query_as(
        r#"
        SELECT status, COUNT(*) AS cnt
        FROM documents
        GROUP BY status
        ORDER BY cnt DESC, status ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let year_rows: Vec<(String,)> = sqlx::query_as(
        r#"
        SELECT DISTINCT substr(COALESCE(statement_date, created_at), 1, 4) AS yr
        FROM documents
        WHERE length(COALESCE(statement_date, created_at)) >= 4
        ORDER BY yr DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(DocumentVaultResponse {
        items,
        total,
        summary: DocumentVaultSummary {
            total_count,
            total_bytes,
            by_kind: kind_rows
                .into_iter()
                .map(|(kind, count, total_bytes)| DocumentVaultKindStat {
                    kind,
                    count,
                    total_bytes,
                })
                .collect(),
            by_status: status_rows
                .into_iter()
                .map(|(status, count)| DocumentVaultStatusStat { status, count })
                .collect(),
            years: year_rows
                .into_iter()
                .map(|(y,)| y)
                .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
                .collect(),
        },
    }))
}

async fn get_document(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<DocumentRecord>> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;
    Ok(Json(doc))
}

#[derive(Deserialize)]
struct UpdateDocumentRequest {
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    account_id: Option<Option<String>>,
}

async fn update_document(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateDocumentRequest>,
) -> AppResult<Json<DocumentRecord>> {
    let existing = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;

    let next_account_id = match req.account_id {
        Some(v) => v
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        None => existing.account_id.clone(),
    };

    if let Some(ref acct_id) = next_account_id {
        let exists: Option<(String,)> =
            sqlx::query_as("SELECT id FROM accounts WHERE id = ?1")
                .bind(acct_id)
                .fetch_optional(&state.pool)
                .await?;
        if exists.is_none() {
            return Err(AppError::BadRequest("Selected account not found".to_string()));
        }
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE documents SET account_id = ?1 WHERE id = ?2")
        .bind(&next_account_id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;

    if existing.document_kind == "paystub" {
        sqlx::query("UPDATE paystubs SET deposit_account_id = ?1 WHERE document_id = ?2")
            .bind(&next_account_id)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    } else if existing.document_kind == "mortgage" {
        sqlx::query("UPDATE mortgage_statements SET account_id = ?1 WHERE document_id = ?2")
            .bind(&next_account_id)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;

    let updated = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(updated))
}

#[derive(Serialize)]
struct UploadItemOutcome {
    filename: String,
    document: Option<DocumentRecord>,
    error: Option<String>,
}

async fn upload_documents(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<Vec<UploadItemOutcome>>> {
    let mut explicit_account_id: Option<String> = None;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "account_id" {
            if let Ok(val) = field.text().await {
                let trimmed = val.trim().to_string();
                if !trimmed.is_empty() {
                    explicit_account_id = Some(trimmed);
                }
            }
            continue;
        }
        let filename = field
            .file_name()
            .map(ToString::to_string)
            .unwrap_or_else(|| "upload.bin".to_string());
        let data = field
            .bytes()
            .await
            .map_err(|e| AppError::BadRequest(format!("Failed reading uploaded file: {e}")))?;
        files.push((filename, data.to_vec()));
    }

    if files.is_empty() {
        return Err(AppError::BadRequest(
            "No files provided in multipart upload".to_string(),
        ));
    }

    let mut outcomes = Vec::new();
    for (filename, bytes) in files {
        match ingest_file_bytes(
            &state.pool,
            &state.config,
            &filename,
            &bytes,
            "upload",
            explicit_account_id.clone(),
        )
        .await
        {
            Ok(doc) => outcomes.push(UploadItemOutcome {
                filename,
                document: Some(doc),
                error: None,
            }),
            Err(err) => outcomes.push(UploadItemOutcome {
                filename,
                document: None,
                error: Some(err.to_string()),
            }),
        }
    }

    Ok(Json(outcomes))
}

async fn trigger_folder_scan(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    let count = scan_inbox_once(&state.pool, &state.config)
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({
        "ingested": count,
        "inbox_dir": state.config.inbox_dir().display().to_string()
    })))
}

async fn reparse_all_handler(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    let reparsed = reparse_all_staged(&state.pool, &state.config).await?;
    Ok(Json(serde_json::json!({ "reparsed": reparsed })))
}

/// Activity the current parsers find in committed statements that have none yet.
async fn preview_statement_activity(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<ActivityImportReport>> {
    Ok(Json(
        statement_activity::import_statement_activity(&state.pool, &state.config, true).await?,
    ))
}

/// Adds that activity to the ledger and links transfers.
async fn import_statement_activity(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<ActivityImportReport>> {
    Ok(Json(
        statement_activity::import_statement_activity(&state.pool, &state.config, false).await?,
    ))
}

#[derive(Deserialize)]
struct ServeFileQuery {
    download: Option<bool>,
}

async fn serve_document_file(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Query(q): Query<ServeFileQuery>,
) -> AppResult<Response> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;

    let abs_path = state.config.archive_dir().join(&doc.stored_path);
    let bytes = tokio::fs::read(&abs_path)
        .await
        .map_err(|e| AppError::NotFound(format!("Archived file missing: {e}")))?;

    let safe_name = doc
        .original_filename
        .replace(['"', '\r', '\n'], "");
    let disposition = if q.download.unwrap_or(false) {
        format!("attachment; filename=\"{safe_name}\"")
    } else {
        format!("inline; filename=\"{safe_name}\"")
    };

    let resp = (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, doc.mime_type),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response();

    Ok(resp)
}

async fn reparse_handler(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ReparseRequest>,
) -> AppResult<Json<DocumentRecord>> {
    let updated = reparse_document(&state.pool, &state.config, &id, req).await?;
    Ok(Json(updated))
}

/// Reimport a committed document: remove the records it created, then re-parse the stored
/// file and return it to staging for review and re-commit.
async fn reimport_handler(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;
    if !state.config.archive_dir().join(&doc.stored_path).exists() {
        return Err(AppError::BadRequest(
            "Original file is missing from the archive; cannot reimport".to_string(),
        ));
    }

    // Parse first: if the file no longer parses, nothing has been deleted yet. The
    // document's own rows are left out of duplicate detection since they get replaced.
    let payload = reparse_payload(
        &state.pool,
        &state.config,
        &doc,
        ReparseRequest {
            csv_config: None,
            save_profile_name: None,
            institution: None,
            forced_document_kind: None,
            account_id: doc.account_id.clone(),
        },
        true,
    )
    .await?;

    // Swap old records for the new staged payload atomically.
    let mut tx = state.pool.begin().await?;
    let deleted = delete_document_records(&mut tx, &id).await?;
    write_reparsed_payload(&mut tx, &id, &payload).await?;
    tx.commit().await?;

    let document = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(serde_json::json!({ "document": document, "deleted_records": deleted })))
}

async fn commit_handler(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<CommitDocumentRequest>,
) -> AppResult<Json<CommitResult>> {
    let result = commit_document(&state.pool, &id, req).await?;
    Ok(Json(result))
}

async fn discard_document(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("UPDATE documents SET status = 'discarded' WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize, Default)]
struct DeleteDocumentQuery {
    #[serde(default)]
    delete_records: bool,
}

#[derive(Serialize, Default)]
struct DeletedDocumentRecords {
    transactions: u64,
    balance_snapshots: u64,
    paystubs: u64,
    bill_payments: u64,
    mortgage_statements: u64,
    investment_statements: u64,
    w2_forms: u64,
    tax_returns: u64,
    total: u64,
}

#[derive(Serialize)]
struct DeleteDocumentResponse {
    ok: bool,
    deleted_records: DeletedDocumentRecords,
}

async fn delete_document_records(
    tx: &mut sqlx::SqliteConnection,
    id: &str,
) -> AppResult<DeletedDocumentRecords> {
    let mut deleted = DeletedDocumentRecords::default();
    let affected_snapshot_accounts: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT account_id FROM balance_snapshots WHERE document_id = ?1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;

    deleted.transactions = sqlx::query("DELETE FROM transactions WHERE document_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    deleted.balance_snapshots =
        sqlx::query("DELETE FROM balance_snapshots WHERE document_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    deleted.paystubs = sqlx::query("DELETE FROM paystubs WHERE document_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    deleted.bill_payments = sqlx::query("DELETE FROM bill_payments WHERE document_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    deleted.mortgage_statements =
        sqlx::query("DELETE FROM mortgage_statements WHERE document_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    // investment_holdings cascade via statement_id ON DELETE CASCADE
    deleted.investment_statements =
        sqlx::query("DELETE FROM investment_statements WHERE document_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    deleted.w2_forms = sqlx::query("DELETE FROM w2_forms WHERE document_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    deleted.tax_returns = sqlx::query("DELETE FROM tax_returns WHERE document_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();

    deleted.total = deleted.transactions
        + deleted.balance_snapshots
        + deleted.paystubs
        + deleted.bill_payments
        + deleted.mortgage_statements
        + deleted.investment_statements
        + deleted.w2_forms
        + deleted.tax_returns;

    // Keep account balances synced to the newest remaining snapshot if any snapshot was deleted
    for (acct_id,) in affected_snapshot_accounts {
        let latest: Option<(String, i64)> = sqlx::query_as(
            "SELECT snapshot_date, balance_cents FROM balance_snapshots WHERE account_id = ?1 ORDER BY snapshot_date DESC LIMIT 1",
        )
        .bind(&acct_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((snap_date, bal)) = latest {
            sqlx::query(
                "UPDATE accounts SET current_balance_cents = ?1, balance_updated_at = ?2, updated_at = datetime('now') WHERE id = ?3",
            )
            .bind(bal)
            .bind(&snap_date)
            .bind(&acct_id)
            .execute(&mut *tx)
            .await?;
        }
    }
    Ok(deleted)
}

async fn delete_document(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Query(q): Query<DeleteDocumentQuery>,
) -> AppResult<Json<DeleteDocumentResponse>> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;

    let mut tx = state.pool.begin().await?;
    let mut deleted = DeletedDocumentRecords::default();

    if q.delete_records {
        deleted = delete_document_records(&mut tx, &id).await?;
    }

    let doc_res = sqlx::query("DELETE FROM documents WHERE id = ?1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    if doc_res.rows_affected() == 0 {
        return Err(AppError::NotFound("Document not found".to_string()));
    }

    tx.commit().await?;

    let abs = state.config.archive_dir().join(&doc.stored_path);
    let _ = tokio::fs::remove_file(abs).await;

    Ok(Json(DeleteDocumentResponse {
        ok: true,
        deleted_records: deleted,
    }))
}
