use std::collections::HashSet;
use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::config::AppConfig;
use crate::db::models::{Account, Category, DocumentRecord, ParserProfile, RecurringBill};
use crate::error::{AppError, AppResult};
use crate::parsers::csv_parser::CsvProfileConfig;
use crate::parsers::detector::{parse_file_deterministic, DetectionOutput};
use crate::parsers::{
    redact_sensitive_pii, ParsedDocument, StagedBill, StagedMortgage, StagedPaystub,
    StagedTaxReturn, StagedTransaction, StagedW2,
};
use crate::rules::{evaluate_rules, load_compiled_rules, train_memory_with_notes};
use crate::services::investments::upsert_investment_statement_tx;

/// Offloads blocking filesystem read + `pdftotext` subprocess execution onto Tokio's blocking pool.
async fn parse_file_blocking(
    path: PathBuf,
    original_filename: String,
    custom_profiles: Vec<ParserProfile>,
    explicit_csv: Option<(String, CsvProfileConfig)>,
    forced_pdf_kind: Option<String>,
) -> anyhow::Result<DetectionOutput> {
    tokio::task::spawn_blocking(move || {
        let csv_ref = explicit_csv.as_ref().map(|(name, cfg)| (name.as_str(), cfg.clone()));
        parse_file_deterministic(
            &path,
            &original_filename,
            &custom_profiles,
            csv_ref,
            forced_pdf_kind.as_deref(),
        )
    })
    .await
    .map_err(|e| anyhow::anyhow!("Document parser task panicked: {e}"))?
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub async fn ingest_file_bytes(
    pool: &SqlitePool,
    config: &AppConfig,
    original_filename: &str,
    bytes: &[u8],
    source: &str,
    explicit_account_id: Option<String>,
) -> AppResult<DocumentRecord> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Uploaded file is empty".to_string()));
    }

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let sha256 = hex::encode(hasher.finalize());

    // Exact file deduplication check
    if let Some(existing) =
        sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE sha256 = ?1")
            .bind(&sha256)
            .fetch_optional(pool)
            .await?
    {
        return Err(AppError::Conflict(format!(
            "Exact file already imported as '{}' (status: {})",
            existing.original_filename, existing.status
        )));
    }

    let doc_id = Uuid::new_v4().to_string();
    let now = Utc::now();
    let rel_dir = PathBuf::from(now.format("%Y").to_string()).join(now.format("%m").to_string());
    let abs_dir = config.archive_dir().join(&rel_dir);
    tokio::fs::create_dir_all(&abs_dir)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;

    let safe_name = format!("{}_{}", &doc_id[..8], sanitize_filename(original_filename));
    let abs_path = abs_dir.join(&safe_name);
    let stored_rel_path = rel_dir.join(&safe_name).to_string_lossy().to_string();

    tokio::fs::write(&abs_path, bytes)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;

    let mime_type = mime_guess::from_path(original_filename)
        .first_or_octet_stream()
        .to_string();

    let custom_profiles =
        sqlx::query_as::<_, ParserProfile>("SELECT * FROM parser_profiles ORDER BY name ASC")
            .fetch_all(pool)
            .await?;

    let (parsed, extracted_text, status, error_message) = match parse_file_blocking(
        abs_path,
        original_filename.to_string(),
        custom_profiles,
        None,
        None,
    )
    .await
    {
        Ok(out) => (
            out.parsed,
            out.extracted_text.map(|t| redact_sensitive_pii(&t)),
            "staged".to_string(),
            None,
        ),
        Err(err) => (
            ParsedDocument {
                warnings: vec![err.to_string()],
                ..Default::default()
            },
            None,
            "error".to_string(),
            Some(err.to_string()),
        ),
    };

    let mut parsed = parsed;
    let resolved_account_id = match explicit_account_id {
        Some(id) => Some(id),
        None => auto_match_account(pool, &parsed).await?,
    };

    enrich_parsed_document(pool, &mut parsed, resolved_account_id.as_deref(), None).await?;

    let staged_payload_json = serde_json::to_string(&parsed)
        .map_err(|e| AppError::Internal(e.into()))?;
    let warnings_json = serde_json::to_string(&parsed.warnings)
        .map_err(|e| AppError::Internal(e.into()))?;

    sqlx::query(
        r#"
        INSERT INTO documents (
            id, original_filename, stored_path, mime_type, file_size_bytes, sha256,
            source, document_kind, parser_used, account_id, status,
            extracted_text, staged_payload_json, warnings_json, error_message, statement_date
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
        "#,
    )
    .bind(&doc_id)
    .bind(original_filename)
    .bind(&stored_rel_path)
    .bind(&mime_type)
    .bind(bytes.len() as i64)
    .bind(&sha256)
    .bind(source)
    .bind(&parsed.document_kind)
    .bind(&parsed.parser_used)
    .bind(&resolved_account_id)
    .bind(&status)
    .bind(&extracted_text)
    .bind(&staged_payload_json)
    .bind(&warnings_json)
    .bind(&error_message)
    .bind(&parsed.statement_date)
    .execute(pool)
    .await?;

    let record = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(&doc_id)
        .fetch_one(pool)
        .await?;

    Ok(record)
}

async fn auto_match_account(
    pool: &SqlitePool,
    parsed: &ParsedDocument,
) -> AppResult<Option<String>> {
    let accounts =
        sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE is_archived = 0")
            .fetch_all(pool)
            .await?;

    // Guard: never cross-link if both account and document have different last-4 digits
    let compatible_last4 = |a: &Account| -> bool {
        match (a.last_four.as_deref(), parsed.detected_account_last_four.as_deref()) {
            (Some(al), Some(pl)) if !al.is_empty() && !pl.is_empty() => al == pl,
            _ => true,
        }
    };

    // 1. Exact suggested account name match (preserves owner prefix like "Jane M1 Roth IRA")
    if let Some(ref suggested) = parsed.suggested_account_name {
        let s_lower = suggested.to_lowercase();
        if let Some(acct) = accounts
            .iter()
            .find(|a| a.name.to_lowercase() == s_lower && compatible_last4(a))
        {
            return Ok(Some(acct.id.clone()));
        }
    }

    // 2. Exact last-4 digits match
    if let Some(ref last4) = parsed.detected_account_last_four {
        let matches: Vec<&Account> = accounts
            .iter()
            .filter(|a| a.last_four.as_deref() == Some(last4.as_str()))
            .collect();
        if matches.len() == 1 {
            return Ok(Some(matches[0].id.clone()));
        }
        if matches.len() > 1
            && let Some(ref inst) = parsed.detected_institution
        {
            let inst_l = inst.to_lowercase();
            if let Some(acct) = matches
                .iter()
                .find(|a| a.institution.to_lowercase().contains(&inst_l))
            {
                return Ok(Some(acct.id.clone()));
            }
        }
    }

    // 3. Partial suggested account name match (only when compatible on last-4)
    if let Some(ref suggested) = parsed.suggested_account_name {
        let s_lower = suggested.to_lowercase();
        let matches: Vec<&Account> = accounts
            .iter()
            .filter(|a| {
                compatible_last4(a)
                    && (a.name.to_lowercase().contains(&s_lower)
                        || s_lower.contains(&a.name.to_lowercase()))
            })
            .collect();
        if matches.len() == 1 {
            return Ok(Some(matches[0].id.clone()));
        }
    }

    // 4. Unique institution + suggested account type match (guarding against conflicting last-4)
    if let Some(ref inst) = parsed.detected_institution {
        let inst_lower = inst.to_lowercase();
        let matching: Vec<&Account> = accounts
            .iter()
            .filter(|a| {
                compatible_last4(a)
                    && !a.institution.is_empty()
                    && (a.institution.to_lowercase().contains(&inst_lower)
                        || inst_lower.contains(&a.institution.to_lowercase()))
                    && parsed
                        .suggested_account_type
                        .as_deref()
                        .is_none_or(|t| a.account_type == t)
            })
            .collect();
        if matching.len() == 1 {
            return Ok(Some(matching[0].id.clone()));
        }
    }

    Ok(None)
}

/// Categorize staged rows and flag duplicates of existing ledger rows.
///
/// `exclude_document_id` leaves that document's own rows out of duplicate detection, so a
/// reimport (which replaces those rows) doesn't flag every row as a duplicate of itself.
pub async fn enrich_parsed_document(
    pool: &SqlitePool,
    parsed: &mut ParsedDocument,
    account_id: Option<&str>,
    exclude_document_id: Option<&str>,
) -> AppResult<()> {
    let compiled_rules = load_compiled_rules(pool).await?;
    let merchant_memory = train_memory_with_notes(pool).await?;
    let categories = sqlx::query_as::<_, Category>("SELECT * FROM categories")
        .fetch_all(pool)
        .await?;
    let cat_map: std::collections::HashMap<String, String> = categories
        .iter()
        .map(|c| (c.id.clone(), c.name.clone()))
        .collect();
    let uncat_id = categories
        .iter()
        .find(|c| c.name == "Uncategorized")
        .map(|c| c.id.clone());

    // Fetch existing dedup hashes & external IDs for duplicate highlighting
    let mut existing_hashes: HashSet<String> = HashSet::new();
    let mut existing_ext_ids: HashSet<String> = HashSet::new();
    if let Some(acct_id) = account_id {
        let rows: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT dedup_hash, external_tx_id FROM transactions \
             WHERE account_id = ?1 AND (?2 IS NULL OR document_id IS NOT ?2)",
        )
        .bind(acct_id)
        .bind(exclude_document_id)
        .fetch_all(pool)
        .await?;
        for (dh, ext) in rows {
            if let Some(h) = dh {
                existing_hashes.insert(h);
            }
            if let Some(e) = ext {
                existing_ext_ids.insert(e);
            }
        }
    }

    for tx in &mut parsed.transactions {
        // Tier 1: Deterministic explicit rules
        let outcome = evaluate_rules(
            &compiled_rules,
            &tx.merchant,
            &tx.raw_description,
            account_id,
            tx.amount_cents,
        );
        if let Some(m) = outcome.merchant {
            tx.merchant = m;
        }

        // Tier 2: Pure-Rust learned merchant memory (exact normalized match + token similarity)
        let learned = if outcome.category_id.is_none() {
            merchant_memory.predict(&tx.merchant, &tx.raw_description)
        } else {
            None
        };

        if let Some(cid) = outcome
            .category_id
            .or_else(|| learned.as_ref().map(|l| l.category_id.clone()))
            .or_else(|| uncat_id.clone())
        {
            tx.category_name = cat_map.get(&cid).cloned();
            tx.category_id = Some(cid);
        }
        if let Some(tr) = outcome.is_transfer {
            tx.is_transfer = tr;
        } else if !tx.is_transfer
            && let Some(ref l) = learned
            && l.is_transfer
        {
            tx.is_transfer = true;
        }

        let is_dup = existing_hashes.contains(&tx.dedup_hash)
            || tx
                .external_tx_id
                .as_ref()
                .is_some_and(|e| existing_ext_ids.contains(e));
        tx.is_duplicate = is_dup;
        if is_dup {
            tx.include = false;
        }
    }

    // Auto-match staged bill against recurring bills
    if let Some(ref mut bill) = parsed.bill {
        let recurring =
            sqlx::query_as::<_, RecurringBill>("SELECT * FROM recurring_bills WHERE is_active = 1")
                .fetch_all(pool)
                .await?;
        if let Some(id) =
            crate::services::bill_patterns::best_bill_match_for_vendor(&bill.vendor, &recurring)
        {
            bill.matched_bill_id = Some(id.to_string());
        }
    }

    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct ReparseRequest {
    pub csv_config: Option<CsvProfileConfig>,
    pub save_profile_name: Option<String>,
    pub institution: Option<String>,
    pub forced_document_kind: Option<String>,
    pub account_id: Option<String>,
}

/// Result of re-running the parsers on an archived document, not yet written to the DB.
pub struct ReparsedPayload {
    parsed: ParsedDocument,
    account_id: Option<String>,
    redacted_text: Option<String>,
}

/// Re-run the parsers on a document's archived file and enrich the result. Writes nothing
/// except an optional saved CSV profile, so a failure leaves the document untouched.
pub async fn reparse_payload(
    pool: &SqlitePool,
    config: &AppConfig,
    doc: &DocumentRecord,
    req: ReparseRequest,
    exclude_own_rows_from_dedup: bool,
) -> AppResult<ReparsedPayload> {
    let abs_path = config.archive_dir().join(&doc.stored_path);

    if let (Some(profile_name), Some(csv_cfg)) = (&req.save_profile_name, &req.csv_config)
        && !profile_name.trim().is_empty()
    {
        let cfg_json =
            serde_json::to_string(csv_cfg).map_err(|e| AppError::Internal(e.into()))?;
        sqlx::query(
            r#"
            INSERT INTO parser_profiles (id, name, format, institution, default_account_id, config_json, is_builtin)
            VALUES (?1, ?2, 'csv', ?3, ?4, ?5, 0)
            ON CONFLICT(name) DO UPDATE SET
                config_json = excluded.config_json,
                institution = excluded.institution,
                default_account_id = excluded.default_account_id,
                updated_at = datetime('now')
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(profile_name.trim())
        .bind(req.institution.as_deref().unwrap_or(""))
        .bind(&req.account_id)
        .bind(&cfg_json)
        .execute(pool)
        .await?;
    }

    let custom_profiles =
        sqlx::query_as::<_, ParserProfile>("SELECT * FROM parser_profiles ORDER BY name ASC")
            .fetch_all(pool)
            .await?;

    let explicit_csv = req.csv_config.as_ref().map(|c| {
        (
            req.save_profile_name
                .as_deref()
                .unwrap_or("Manual CSV Column Mapping")
                .to_string(),
            c.clone(),
        )
    });

    let out = parse_file_blocking(
        abs_path,
        doc.original_filename.clone(),
        custom_profiles,
        explicit_csv,
        req.forced_document_kind.clone(),
    )
    .await
    .map_err(AppError::Internal)?;

    let mut parsed = out.parsed;
    let account_id = match req.account_id {
        Some(id) => Some(id),
        None => auto_match_account(pool, &parsed).await?,
    };
    let exclude = exclude_own_rows_from_dedup.then_some(doc.id.as_str());
    enrich_parsed_document(pool, &mut parsed, account_id.as_deref(), exclude).await?;

    Ok(ReparsedPayload {
        parsed,
        account_id,
        redacted_text: out.extracted_text.map(|t| redact_sensitive_pii(&t)),
    })
}

impl ReparsedPayload {
    pub fn into_parsed(self) -> ParsedDocument {
        self.parsed
    }
}

/// Store a re-parsed payload and put the document back into staging.
pub async fn write_reparsed_payload(
    conn: &mut sqlx::SqliteConnection,
    doc_id: &str,
    payload: &ReparsedPayload,
) -> AppResult<()> {
    let parsed = &payload.parsed;
    let staged_json =
        serde_json::to_string(parsed).map_err(|e| AppError::Internal(e.into()))?;
    let warnings_json =
        serde_json::to_string(&parsed.warnings).map_err(|e| AppError::Internal(e.into()))?;
    sqlx::query(
        r#"
        UPDATE documents
        SET document_kind = ?1, parser_used = ?2, account_id = ?3, status = 'staged',
            extracted_text = ?4, staged_payload_json = ?5, warnings_json = ?6,
            error_message = NULL, statement_date = ?7, committed_at = NULL
        WHERE id = ?8
        "#,
    )
    .bind(&parsed.document_kind)
    .bind(&parsed.parser_used)
    .bind(&payload.account_id)
    .bind(&payload.redacted_text)
    .bind(&staged_json)
    .bind(&warnings_json)
    .bind(&parsed.statement_date)
    .bind(doc_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn reparse_document(
    pool: &SqlitePool,
    config: &AppConfig,
    doc_id: &str,
    req: ReparseRequest,
) -> AppResult<DocumentRecord> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(doc_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;

    let payload = reparse_payload(pool, config, &doc, req, false).await?;
    let mut conn = pool.acquire().await?;
    write_reparsed_payload(&mut conn, doc_id, &payload).await?;

    let updated = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(doc_id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(updated)
}

/// Re-run deterministic parsers on all staged & error documents (useful after parser upgrades or adding accounts/rules).
pub async fn reparse_all_staged(pool: &SqlitePool, config: &AppConfig) -> AppResult<usize> {
    let docs = sqlx::query_as::<_, DocumentRecord>(
        "SELECT * FROM documents WHERE status IN ('staged', 'error') ORDER BY created_at ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut count = 0usize;
    for doc in docs {
        let res = reparse_document(
            pool,
            config,
            &doc.id,
            ReparseRequest {
                csv_config: None,
                save_profile_name: None,
                institution: None,
                forced_document_kind: None,
                account_id: None,
            },
        )
        .await;
        if res.is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

#[derive(Debug, Deserialize)]
pub struct CommitDocumentRequest {
    pub account_id: Option<String>,
    pub payload: ParsedDocument,
    #[serde(default = "default_true")]
    pub record_balance_snapshot: bool,
    pub deposit_account_id: Option<String>,
    pub retirement_account_id: Option<String>,
    pub hsa_account_id: Option<String>,
    #[serde(default)]
    pub create_paystub_deposit_tx: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct CommitResult {
    pub document_id: String,
    pub transactions_inserted: usize,
    pub transactions_skipped: usize,
    pub balance_snapshot_recorded: bool,
    /// Transfer pairs linked automatically by this commit.
    pub transfers_linked: usize,
    pub paystub_id: Option<String>,
    pub bill_payment_id: Option<String>,
    pub mortgage_statement_id: Option<String>,
    pub w2_id: Option<String>,
    pub tax_return_id: Option<String>,
    pub investment_statement_id: Option<String>,
    pub holdings_inserted: usize,
}

pub(crate) async fn commit_transactions(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    account_id: Option<&str>,
    transactions: &[StagedTransaction],
) -> AppResult<(usize, usize)> {
    let included_txs: Vec<_> = transactions.iter().filter(|t| t.include).collect();
    if included_txs.is_empty() {
        return Ok((0, 0));
    }
    let acct_id = account_id.ok_or_else(|| {
        AppError::BadRequest(
            "Please select an account before committing transactions".to_string(),
        )
    })?;

    let mut inserted = 0usize;
    let mut skipped = 0usize;
    for t in included_txs {
        let dup: Option<(String,)> = sqlx::query_as(
            r#"
            SELECT id FROM transactions
            WHERE account_id = ?1 AND (
                (dedup_hash IS NOT NULL AND dedup_hash = ?2)
                OR (external_tx_id IS NOT NULL AND ?3 IS NOT NULL AND external_tx_id = ?3)
            )
            LIMIT 1
            "#,
        )
        .bind(acct_id)
        .bind(&t.dedup_hash)
        .bind(&t.external_tx_id)
        .fetch_optional(&mut **tx_db)
        .await?;

        if dup.is_some() {
            skipped += 1;
            continue;
        }

        sqlx::query(
            r#"
            INSERT INTO transactions (
                id, account_id, tx_date, post_date, merchant, raw_description,
                amount_cents, category_id, is_transfer, notes, document_id, dedup_hash, external_tx_id
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(acct_id)
        .bind(&t.tx_date)
        .bind(&t.post_date)
        .bind(&t.merchant)
        .bind(&t.raw_description)
        .bind(t.amount_cents)
        .bind(&t.category_id)
        .bind(if t.is_transfer { 1 } else { 0 })
        .bind(&t.notes)
        .bind(doc_id)
        .bind(&t.dedup_hash)
        .bind(&t.external_tx_id)
        .execute(&mut **tx_db)
        .await?;

        inserted += 1;
    }

    Ok((inserted, skipped))
}

async fn commit_balance_snapshot(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    original_filename: &str,
    account_id: Option<&str>,
    payload: &ParsedDocument,
    record_balance_snapshot: bool,
) -> AppResult<bool> {
    let effective_ending_bal = payload.ending_balance_cents.or_else(|| {
        payload
            .mortgage
            .as_ref()
            .filter(|m| m.unpaid_principal_cents > 0)
            .map(|m| m.unpaid_principal_cents)
    });
    if !record_balance_snapshot {
        return Ok(false);
    }
    let Some(bal_cents) = effective_ending_bal else {
        return Ok(false);
    };

    let Some(acct_id) = account_id else {
        if payload.mortgage.is_none() {
            return Err(AppError::BadRequest(
                "Please select or create an account before committing a balance snapshot"
                    .to_string(),
            ));
        }
        return Ok(false);
    };

    let acct = sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ?1")
        .bind(acct_id)
        .fetch_one(&mut **tx_db)
        .await?;

    let normalized_bal = if acct.account_class == "liability" {
        bal_cents.abs()
    } else {
        bal_cents
    };

    let snap_date = payload
        .statement_date
        .clone()
        .or_else(|| payload.mortgage.as_ref().map(|m| m.statement_date.clone()))
        .unwrap_or_else(crate::date_util::today_str);
    let snap_date = crate::date_util::normalize_iso_date(&snap_date).ok_or_else(|| {
        AppError::BadRequest(format!(
            "Invalid statement date '{snap_date}' for the balance snapshot. Expected YYYY-MM-DD."
        ))
    })?;

    sqlx::query(
        r#"
        INSERT INTO balance_snapshots (id, account_id, snapshot_date, balance_cents, source, document_id, notes)
        VALUES (?1, ?2, ?3, ?4, 'document', ?5, ?6)
        ON CONFLICT(account_id, snapshot_date) DO UPDATE SET
            balance_cents = excluded.balance_cents,
            source = excluded.source,
            document_id = excluded.document_id
        "#,
    )
    .bind(Uuid::new_v4().to_string())
    .bind(acct_id)
    .bind(&snap_date)
    .bind(normalized_bal)
    .bind(doc_id)
    .bind(format!("From {original_filename}"))
    .execute(&mut **tx_db)
    .await?;

    if acct
        .balance_updated_at
        .as_deref()
        .is_none_or(|existing| snap_date.as_str() >= existing)
    {
        sqlx::query(
            "UPDATE accounts SET current_balance_cents = ?1, balance_updated_at = ?2, updated_at = datetime('now') WHERE id = ?3",
        )
        .bind(normalized_bal)
        .bind(&snap_date)
        .bind(acct_id)
        .execute(&mut **tx_db)
        .await?;
    }

    Ok(true)
}

async fn commit_paystub(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    ps: &StagedPaystub,
    req: &CommitDocumentRequest,
) -> AppResult<(String, usize)> {
    let ps_id = Uuid::new_v4().to_string();
    let line_items_json =
        serde_json::to_string(&ps.line_items).unwrap_or_else(|_| "[]".to_string());

    sqlx::query(
        r#"
        INSERT INTO paystubs (
            id, pay_date, period_start, period_end, employer,
            gross_pay_cents, net_pay_cents, federal_tax_cents, state_tax_cents,
            fica_tax_cents, medicare_tax_cents, retirement_401k_cents, hsa_cents,
            health_insurance_cents, other_pretax_cents, post_tax_deductions_cents,
            employer_match_cents, line_items_json,
            deposit_account_id, retirement_account_id, hsa_account_id, document_id
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)
        "#,
    )
    .bind(&ps_id)
    .bind(&ps.pay_date)
    .bind(&ps.period_start)
    .bind(&ps.period_end)
    .bind(&ps.employer)
    .bind(ps.gross_pay_cents)
    .bind(ps.net_pay_cents)
    .bind(ps.federal_tax_cents)
    .bind(ps.state_tax_cents)
    .bind(ps.fica_tax_cents)
    .bind(ps.medicare_tax_cents)
    .bind(ps.retirement_401k_cents)
    .bind(ps.hsa_cents)
    .bind(ps.health_insurance_cents)
    .bind(ps.other_pretax_cents)
    .bind(ps.post_tax_deductions_cents)
    .bind(ps.employer_match_cents)
    .bind(&line_items_json)
    .bind(&req.deposit_account_id)
    .bind(&req.retirement_account_id)
    .bind(&req.hsa_account_id)
    .bind(doc_id)
    .execute(&mut **tx_db)
    .await?;

    let mut extra_txs = 0usize;
    if req.create_paystub_deposit_tx
        && let Some(ref dep_acct) = req.deposit_account_id
        && ps.net_pay_cents > 0
    {
        let salary_cat: Option<(String,)> =
            sqlx::query_as("SELECT id FROM categories WHERE name = 'Income / Salary'")
                .fetch_optional(&mut **tx_db)
                .await?;
        sqlx::query(
            r#"
            INSERT INTO transactions (
                id, account_id, tx_date, merchant, raw_description,
                amount_cents, category_id, is_transfer, document_id
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(dep_acct)
        .bind(&ps.pay_date)
        .bind(format!("{} Payroll", ps.employer))
        .bind(format!("Paystub Net Pay ({})", ps.employer))
        .bind(ps.net_pay_cents)
        .bind(salary_cat.map(|c| c.0))
        .bind(doc_id)
        .execute(&mut **tx_db)
        .await?;
        extra_txs = 1;
    }

    Ok((ps_id, extra_txs))
}

async fn commit_bill(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    bill: &StagedBill,
) -> AppResult<Option<String>> {
    let Some(ref matched_id) = bill.matched_bill_id else {
        return Ok(None);
    };
    let bp_id = Uuid::new_v4().to_string();
    let billing_month = bill
        .billing_month
        .clone()
        .unwrap_or_else(crate::date_util::current_ym);
    let due_date = bill
        .due_date
        .clone()
        .unwrap_or_else(|| format!("{billing_month}-01"));
    let status = if bill.mark_paid { "paid" } else { "upcoming" };
    let paid_date = bill
        .mark_paid
        .then(crate::date_util::today_str);

    sqlx::query(
        r#"
        INSERT INTO bill_payments (id, bill_id, billing_month, due_date, paid_date, amount_cents, status, document_id)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        ON CONFLICT(bill_id, billing_month) DO UPDATE SET
            due_date = excluded.due_date,
            amount_cents = excluded.amount_cents,
            status = excluded.status,
            paid_date = COALESCE(excluded.paid_date, bill_payments.paid_date),
            document_id = excluded.document_id
        "#,
    )
    .bind(&bp_id)
    .bind(matched_id)
    .bind(&billing_month)
    .bind(&due_date)
    .bind(&paid_date)
    .bind(bill.amount_due_cents)
    .bind(status)
    .bind(doc_id)
    .execute(&mut **tx_db)
    .await?;

    Ok(Some(bp_id))
}

async fn commit_mortgage(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    account_id: Option<&str>,
    m: &StagedMortgage,
) -> AppResult<String> {
    let mid = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO mortgage_statements (
            id, account_id, statement_date, due_date, servicer, loan_number_last_four,
            unpaid_principal_cents, escrow_balance_cents, interest_rate_millipct,
            payment_due_cents, principal_due_cents, interest_due_cents, escrow_due_cents,
            ytd_principal_cents, ytd_interest_cents, ytd_escrow_cents, document_id
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
        "#,
    )
    .bind(&mid)
    .bind(account_id)
    .bind(&m.statement_date)
    .bind(&m.due_date)
    .bind(&m.servicer)
    .bind(&m.loan_number_last_four)
    .bind(m.unpaid_principal_cents)
    .bind(m.escrow_balance_cents)
    .bind(m.interest_rate_millipct)
    .bind(m.payment_due_cents)
    .bind(m.principal_due_cents)
    .bind(m.interest_due_cents)
    .bind(m.escrow_due_cents)
    .bind(m.ytd_principal_cents)
    .bind(m.ytd_interest_cents)
    .bind(m.ytd_escrow_cents)
    .bind(doc_id)
    .execute(&mut **tx_db)
    .await?;
    Ok(mid)
}

async fn commit_w2(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    w: &StagedW2,
) -> AppResult<String> {
    let wid = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO w2_forms (
            id, tax_year, employer, employee_name,
            box1_wages_cents, box2_fed_tax_cents, box3_ss_wages_cents, box4_ss_tax_cents,
            box5_medicare_wages_cents, box6_medicare_tax_cents,
            box12_401k_trad_cents, box12_401k_roth_cents, box12_hsa_cents, box12_health_cents,
            box16_state_wages_cents, box17_state_tax_cents, state_code, document_id
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
        "#,
    )
    .bind(&wid)
    .bind(w.tax_year)
    .bind(&w.employer)
    .bind(&w.employee_name)
    .bind(w.box1_wages_cents)
    .bind(w.box2_fed_tax_cents)
    .bind(w.box3_ss_wages_cents)
    .bind(w.box4_ss_tax_cents)
    .bind(w.box5_medicare_wages_cents)
    .bind(w.box6_medicare_tax_cents)
    .bind(w.box12_401k_trad_cents)
    .bind(w.box12_401k_roth_cents)
    .bind(w.box12_hsa_cents)
    .bind(w.box12_health_cents)
    .bind(w.box16_state_wages_cents)
    .bind(w.box17_state_tax_cents)
    .bind(&w.state_code)
    .bind(doc_id)
    .execute(&mut **tx_db)
    .await?;
    Ok(wid)
}

async fn commit_tax_return(
    tx_db: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    doc_id: &str,
    tr: &StagedTaxReturn,
) -> AppResult<String> {
    let trid = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO tax_returns (
            id, tax_year, filing_status, total_income_cents, agi_cents,
            deduction_type, deduction_cents, taxable_income_cents,
            total_tax_cents, total_payments_cents, refund_cents, amount_owed_cents,
            state_tax_cents, document_id
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(tax_year) DO UPDATE SET
            filing_status = excluded.filing_status,
            total_income_cents = excluded.total_income_cents,
            agi_cents = excluded.agi_cents,
            deduction_type = excluded.deduction_type,
            deduction_cents = excluded.deduction_cents,
            taxable_income_cents = excluded.taxable_income_cents,
            total_tax_cents = excluded.total_tax_cents,
            total_payments_cents = excluded.total_payments_cents,
            refund_cents = excluded.refund_cents,
            amount_owed_cents = excluded.amount_owed_cents,
            state_tax_cents = excluded.state_tax_cents,
            document_id = excluded.document_id
        "#,
    )
    .bind(&trid)
    .bind(tr.tax_year)
    .bind(&tr.filing_status)
    .bind(tr.total_income_cents)
    .bind(tr.agi_cents)
    .bind(&tr.deduction_type)
    .bind(tr.deduction_cents)
    .bind(tr.taxable_income_cents)
    .bind(tr.total_tax_cents)
    .bind(tr.total_payments_cents)
    .bind(tr.refund_cents)
    .bind(tr.amount_owed_cents)
    .bind(tr.state_tax_cents)
    .bind(doc_id)
    .execute(&mut **tx_db)
    .await?;
    Ok(trid)
}

pub async fn commit_document(
    pool: &SqlitePool,
    doc_id: &str,
    req: CommitDocumentRequest,
) -> AppResult<CommitResult> {
    let doc = sqlx::query_as::<_, DocumentRecord>("SELECT * FROM documents WHERE id = ?1")
        .bind(doc_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Document not found".to_string()))?;

    if doc.status == "committed" {
        return Err(AppError::Conflict(
            "Document has already been committed".to_string(),
        ));
    }

    let mut account_id = req.account_id.clone().or(doc.account_id.clone());
    let payload = &req.payload;
    if payload.document_kind == "paystub" || payload.paystub.is_some() {
        account_id = req.deposit_account_id.clone().or(req.account_id.clone());
    } else if matches!(payload.document_kind.as_str(), "w2" | "tax_return") {
        account_id = req.account_id.clone();
    }
    let mut tx_db = pool.begin().await?;

    // Claim the document as the first write of the transaction. This takes the
    // SQLite write lock, so a concurrent commit of the same document (e.g. a
    // double-click) waits, then sees the claimed status and is rejected
    // instead of inserting paystubs/W-2s/mortgage statements a second time.
    let claimed = sqlx::query(
        "UPDATE documents SET status = 'committed' WHERE id = ?1 AND status <> 'committed'",
    )
    .bind(doc_id)
    .execute(&mut *tx_db)
    .await?
    .rows_affected();
    if claimed != 1 {
        tx_db.rollback().await?;
        return Err(AppError::Conflict(
            "Document has already been committed".to_string(),
        ));
    }

    let (mut inserted, skipped) =
        commit_transactions(&mut tx_db, doc_id, account_id.as_deref(), &payload.transactions)
            .await?;

    let snapshot_recorded = commit_balance_snapshot(
        &mut tx_db,
        doc_id,
        &doc.original_filename,
        account_id.as_deref(),
        payload,
        req.record_balance_snapshot,
    )
    .await?;

    let paystub_id = if let Some(ref ps) = payload.paystub {
        let (id, extra_txs) = commit_paystub(&mut tx_db, doc_id, ps, &req).await?;
        inserted += extra_txs;
        Some(id)
    } else {
        None
    };

    let bill_payment_id = if let Some(ref bill) = payload.bill {
        commit_bill(&mut tx_db, doc_id, bill).await?
    } else {
        None
    };

    let mortgage_statement_id = if let Some(ref m) = payload.mortgage {
        Some(commit_mortgage(&mut tx_db, doc_id, account_id.as_deref(), m).await?)
    } else {
        None
    };

    let w2_id = if let Some(ref w) = payload.w2 {
        Some(commit_w2(&mut tx_db, doc_id, w).await?)
    } else {
        None
    };

    let tax_return_id = if let Some(ref tr) = payload.tax_return {
        Some(commit_tax_return(&mut tx_db, doc_id, tr).await?)
    } else {
        None
    };

    let (investment_statement_id, holdings_inserted) = if let (Some(inv), Some(acct_id)) =
        (&payload.investment_statement, &account_id)
    {
        let (sid, h_cnt) = upsert_investment_statement_tx(
            &mut tx_db,
            acct_id,
            Some(doc_id),
            inv,
            &format!("From {}", doc.original_filename),
        )
        .await?;
        (Some(sid), h_cnt)
    } else {
        (None, 0)
    };

    let final_payload_json =
        serde_json::to_string(payload).map_err(|e| AppError::Internal(e.into()))?;

    sqlx::query(
        r#"
        UPDATE documents
        SET status = 'committed', account_id = ?1, document_kind = ?2,
            staged_payload_json = ?3, statement_date = ?4, committed_at = datetime('now')
        WHERE id = ?5
        "#,
    )
    .bind(&account_id)
    .bind(&payload.document_kind)
    .bind(&final_payload_json)
    .bind(&payload.statement_date)
    .bind(doc_id)
    .execute(&mut *tx_db)
    .await?;

    // Link the new rows to the other side of any transfer already in the ledger.
    let transfers_linked = crate::services::transfers::auto_match_in(&mut tx_db).await?.linked;
    // Split new mortgage payments (or payments billed by a new mortgage statement).
    crate::services::mortgage_splits::rebuild_in(&mut tx_db).await?;

    tx_db.commit().await?;

    Ok(CommitResult {
        document_id: doc_id.to_string(),
        transactions_inserted: inserted,
        transactions_skipped: skipped,
        transfers_linked,
        balance_snapshot_recorded: snapshot_recorded,
        paystub_id,
        bill_payment_id,
        mortgage_statement_id,
        w2_id,
        tax_return_id,
        investment_statement_id,
        holdings_inserted,
    })
}
