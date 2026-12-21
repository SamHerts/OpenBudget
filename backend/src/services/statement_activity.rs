//! Backfill of activity rows from statements that were committed as balances only.
//!
//! Older imports of Ally, M1 brokerage and Apex IRA statements recorded only the ending
//! balance. The parsers now also read their activity tables, so this re-runs them on every
//! committed statement that has no transactions yet and adds the rows they find (deposits,
//! withdrawals, transfers, and for bank accounts interest), then links transfers.
//!
//! It never changes balances, snapshots, holdings or anything else a document created, and
//! it skips documents that already have transactions, so rows a user excluded or deleted
//! from a reviewed statement are never brought back.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::config::AppConfig;
use crate::db::models::{DocumentRecord, ParserProfile};
use crate::error::{AppError, AppResult};
use crate::parsers::filename::parse_filename_hints;
use crate::parsers::pdf::parse_pdf_text;
use crate::parsers::ParsedDocument;
use crate::services::ingestion::{
    commit_transactions, enrich_parsed_document, reparse_payload, ReparseRequest,
};

#[derive(Debug, Serialize)]
pub struct ActivityDocument {
    pub document_id: String,
    pub filename: String,
    pub account_id: String,
    pub account_name: String,
    pub statement_date: Option<String>,
    pub parser_used: String,
    /// Activity rows the parser read.
    pub found: usize,
    /// Rows not already in the account (what an import adds).
    pub new: usize,
    pub new_amount_cents: i64,
    /// Add-up check and other parser warnings.
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ActivityImportReport {
    pub dry_run: bool,
    pub documents_scanned: usize,
    /// Documents with activity to add, warnings, or errors.
    pub documents: Vec<ActivityDocument>,
    pub transactions_inserted: usize,
    pub transfers_linked: usize,
}

#[derive(Debug, sqlx::FromRow)]
struct Candidate {
    #[sqlx(flatten)]
    doc: DocumentRecord,
    account_name: String,
}

/// Re-runs the parser on a committed document, preferring the text stored at import (no
/// archive file or `pdftotext` needed), and marks rows already in the account.
async fn reparse_committed(
    pool: &SqlitePool,
    config: &AppConfig,
    doc: &DocumentRecord,
    account_id: &str,
    profiles: &[ParserProfile],
) -> AppResult<ParsedDocument> {
    let stored_text = doc
        .extracted_text
        .as_deref()
        .filter(|t| !t.trim().is_empty() && doc.mime_type == "application/pdf");
    let Some(text) = stored_text else {
        let payload = reparse_payload(
            pool,
            config,
            doc,
            ReparseRequest {
                csv_config: None,
                save_profile_name: None,
                institution: None,
                forced_document_kind: None,
                account_id: Some(account_id.to_string()),
            },
            true,
        )
        .await?;
        return Ok(payload.into_parsed());
    };
    let mut parsed = parse_pdf_text(text, &doc.original_filename, profiles, None);
    parsed.apply_filename_hints(&parse_filename_hints(&doc.original_filename));
    enrich_parsed_document(pool, &mut parsed, Some(account_id), Some(&doc.id)).await?;
    Ok(parsed)
}

/// Finds (and unless `dry_run`, imports) activity in committed statements that have none.
pub async fn import_statement_activity(
    pool: &SqlitePool,
    config: &AppConfig,
    dry_run: bool,
) -> AppResult<ActivityImportReport> {
    let candidates: Vec<Candidate> = sqlx::query_as(
        r#"
        SELECT d.*, a.name AS account_name
        FROM documents d
        JOIN accounts a ON a.id = d.account_id
        WHERE d.status = 'committed'
          AND d.document_kind IN ('statement', 'balance_statement')
          AND NOT EXISTS (SELECT 1 FROM transactions t WHERE t.document_id = d.id)
        ORDER BY a.name, COALESCE(d.statement_date, d.created_at)
        "#,
    )
    .fetch_all(pool)
    .await?;
    let profiles =
        sqlx::query_as::<_, ParserProfile>("SELECT * FROM parser_profiles ORDER BY name ASC")
            .fetch_all(pool)
            .await?;

    let documents_scanned = candidates.len();
    let mut documents = Vec::new();
    let mut to_import: Vec<(String, String, ParsedDocument)> = Vec::new();

    for Candidate { doc, account_name } in candidates {
        let account_id = doc.account_id.clone().unwrap_or_default();
        let mut entry = ActivityDocument {
            document_id: doc.id.clone(),
            filename: doc.original_filename.clone(),
            account_id: account_id.clone(),
            account_name,
            statement_date: doc.statement_date.clone(),
            parser_used: doc.parser_used.clone(),
            found: 0,
            new: 0,
            new_amount_cents: 0,
            warnings: Vec::new(),
            error: None,
        };
        match reparse_committed(pool, config, &doc, &account_id, &profiles).await {
            Err(e) => {
                entry.error = Some(e.to_string());
                documents.push(entry);
            }
            Ok(parsed) => {
                entry.parser_used = parsed.parser_used.clone();
                entry.found = parsed.transactions.len();
                let fresh = parsed.transactions.iter().filter(|t| t.include && !t.is_duplicate);
                entry.new = fresh.clone().count();
                entry.new_amount_cents = fresh.map(|t| t.amount_cents).sum();
                entry.warnings = parsed.warnings.clone();
                if entry.found == 0 && entry.warnings.is_empty() {
                    continue;
                }
                if entry.new > 0 {
                    to_import.push((doc.id.clone(), account_id, parsed));
                }
                documents.push(entry);
            }
        }
    }

    let mut report = ActivityImportReport {
        dry_run,
        documents_scanned,
        documents,
        transactions_inserted: 0,
        transfers_linked: 0,
    };
    if dry_run || to_import.is_empty() {
        return Ok(report);
    }

    let mut tx_db = pool.begin().await?;
    for (doc_id, account_id, parsed) in &to_import {
        let (inserted, _) =
            commit_transactions(&mut tx_db, doc_id, Some(account_id), &parsed.transactions).await?;
        report.transactions_inserted += inserted;

        // Keep the stored payload in step so the document shows its rows. Balances,
        // holdings and the statement date stay as committed.
        let (stored,): (Option<String>,) =
            sqlx::query_as("SELECT staged_payload_json FROM documents WHERE id = ?1")
                .bind(doc_id)
                .fetch_one(&mut *tx_db)
                .await?;
        let mut payload = stored
            .and_then(|j| serde_json::from_str::<ParsedDocument>(&j).ok())
            .unwrap_or_else(|| parsed.clone());
        payload.transactions = parsed.transactions.clone();
        payload.warnings = parsed.warnings.clone();
        payload.parser_used = parsed.parser_used.clone();
        payload.document_kind = parsed.document_kind.clone();
        let payload_json =
            serde_json::to_string(&payload).map_err(|e| AppError::Internal(e.into()))?;
        let warnings_json =
            serde_json::to_string(&payload.warnings).map_err(|e| AppError::Internal(e.into()))?;
        sqlx::query(
            r#"
            UPDATE documents
            SET staged_payload_json = ?1, warnings_json = ?2, parser_used = ?3, document_kind = ?4
            WHERE id = ?5
            "#,
        )
        .bind(&payload_json)
        .bind(&warnings_json)
        .bind(&payload.parser_used)
        .bind(&payload.document_kind)
        .bind(doc_id)
        .execute(&mut *tx_db)
        .await?;
    }
    report.transfers_linked = crate::services::transfers::auto_match_in(&mut tx_db).await?.linked;
    crate::services::mortgage_splits::rebuild_in(&mut tx_db).await?;
    tx_db.commit().await?;
    Ok(report)
}
