use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::RecurringBill;
use crate::error::{AppError, AppResult};
use crate::services::analytics::{
    compute_bills_for_month, default_current_month, occurrence_due_date_for_month, BillStatusItem,
};
use crate::services::bill_patterns::{
    default_bill_pattern, generate_regex_from_transactions, literal_pattern_to_regex,
    validate_bill_match_type, validate_bill_pattern, BillVendorMatcher, PatternSourceTx,
};
use crate::services::bills_discovery::{
    discover_recurring_bills, dismiss_fingerprint, reset_dismissed_fingerprints,
    DiscoverBillsResponse,
};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_bills).post(create_bill))
        .route("/bulk", post(bulk_create_bills))
        .route("/pattern/preview", post(preview_bill_pattern))
        .route("/pattern/generate", post(generate_bill_pattern))
        .route("/discover", get(discover_bills))
        .route("/discover/dismiss", post(dismiss_discovered_bill))
        .route(
            "/discover/reset-dismissed",
            post(reset_dismissed_discovered_bills),
        )
        .route("/{id}", patch(update_bill).delete(delete_bill))
        .route("/{id}/pay", post(mark_bill_paid).delete(unmark_bill_paid))
}

const VALID_FREQUENCIES: &[&str] = &[
    "weekly",
    "biweekly",
    "monthly",
    "quarterly",
    "semiannual",
    "annual",
];

fn validate_frequency(freq: &str) -> AppResult<String> {
    let f = freq.trim().to_ascii_lowercase();
    if VALID_FREQUENCIES.contains(&f.as_str()) {
        Ok(f)
    } else {
        Err(AppError::BadRequest(format!(
            "Invalid frequency '{freq}'. Expected one of: {}",
            VALID_FREQUENCIES.join(", ")
        )))
    }
}

/// Normalizes an optional anchor date: blank -> None, otherwise must be YYYY-MM-DD.
fn normalize_anchor(raw: Option<&str>) -> AppResult<Option<String>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .map(|d| Some(d.format("%Y-%m-%d").to_string()))
            .map_err(|_| AppError::BadRequest(format!("Invalid anchor_date '{s}'. Expected YYYY-MM-DD."))),
    }
}

#[derive(Deserialize)]
struct MonthQuery {
    month: Option<String>,
}

async fn list_bills(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<Vec<BillStatusItem>>> {
    let month = q.month.unwrap_or_else(default_current_month);
    let items = compute_bills_for_month(&state.pool, &month).await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
struct CreateBillRequest {
    name: String,
    #[serde(default)]
    vendor_pattern: String,
    #[serde(default = "default_match_type")]
    vendor_match_type: String,
    category_id: Option<String>,
    account_id: Option<String>,
    expected_amount_cents: i64,
    #[serde(default)]
    offset_cents: i64,
    #[serde(default)]
    offset_pattern: String,
    #[serde(default)]
    offset_label: String,
    #[serde(default = "default_freq")]
    frequency: String,
    #[serde(default = "default_day")]
    due_day: i64,
    #[serde(default = "default_true")]
    autopay: bool,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    anchor_date: Option<String>,
}

fn default_match_type() -> String {
    "contains".to_string()
}
fn default_freq() -> String {
    "monthly".to_string()
}
fn default_day() -> i64 {
    1
}
fn default_true() -> bool {
    true
}

async fn insert_bill(
    conn: &mut sqlx::SqliteConnection,
    req: &CreateBillRequest,
) -> AppResult<RecurringBill> {
    let id = Uuid::new_v4().to_string();
    let frequency = validate_frequency(&req.frequency)?;
    let anchor = normalize_anchor(req.anchor_date.as_deref())?;
    let match_type = validate_bill_match_type(&req.vendor_match_type)?;
    let vendor_pat = if req.vendor_pattern.trim().is_empty() {
        default_bill_pattern(&match_type, &req.name)
    } else {
        req.vendor_pattern.trim().to_string()
    };
    validate_bill_pattern(&match_type, &vendor_pat)?;

    sqlx::query(
        r#"
        INSERT INTO recurring_bills (
            id, name, vendor_pattern, vendor_match_type, category_id, account_id,
            expected_amount_cents, offset_cents, offset_pattern, offset_label,
            frequency, due_day, autopay, notes, anchor_date
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
        "#,
    )
    .bind(&id)
    .bind(req.name.trim())
    .bind(&vendor_pat)
    .bind(&match_type)
    .bind(&req.category_id)
    .bind(&req.account_id)
    .bind(req.expected_amount_cents)
    .bind(req.offset_cents.max(0))
    .bind(req.offset_pattern.trim())
    .bind(req.offset_label.trim())
    .bind(&frequency)
    .bind(req.due_day.clamp(1, 31))
    .bind(if req.autopay { 1 } else { 0 })
    .bind(&req.notes)
    .bind(&anchor)
    .execute(&mut *conn)
    .await?;

    let row = sqlx::query_as::<_, RecurringBill>("SELECT * FROM recurring_bills WHERE id = ?1")
        .bind(&id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(row)
}

async fn create_bill(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateBillRequest>,
) -> AppResult<Json<RecurringBill>> {
    if req.name.trim().is_empty() {
        return Err(AppError::BadRequest("Bill name is required".to_string()));
    }
    let mut conn = state.pool.acquire().await?;
    let row = insert_bill(&mut conn, &req).await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct UpdateBillRequest {
    name: Option<String>,
    vendor_pattern: Option<String>,
    vendor_match_type: Option<String>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    category_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    account_id: Option<Option<String>>,
    expected_amount_cents: Option<i64>,
    offset_cents: Option<i64>,
    offset_pattern: Option<String>,
    offset_label: Option<String>,
    frequency: Option<String>,
    due_day: Option<i64>,
    autopay: Option<bool>,
    is_active: Option<bool>,
    notes: Option<String>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    anchor_date: Option<Option<String>>,
}

async fn update_bill(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateBillRequest>,
) -> AppResult<Json<RecurringBill>> {
    let existing =
        sqlx::query_as::<_, RecurringBill>("SELECT * FROM recurring_bills WHERE id = ?1")
            .bind(&id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Recurring bill not found".to_string()))?;

    let cat_id = match req.category_id {
        Some(v) => v.filter(|s| !s.trim().is_empty()),
        None => existing.category_id,
    };
    let acct_id = match req.account_id {
        Some(v) => v.filter(|s| !s.trim().is_empty()),
        None => existing.account_id,
    };
    let frequency = match req.frequency.as_deref() {
        Some(f) => validate_frequency(f)?,
        None => existing.frequency,
    };
    let anchor = match req.anchor_date {
        Some(v) => normalize_anchor(v.as_deref())?,
        None => existing.anchor_date,
    };
    let old_match_type = existing.vendor_match_type.trim().to_ascii_lowercase();
    let match_type = match req.vendor_match_type.as_deref() {
        Some(mt) => validate_bill_match_type(mt)?,
        None => {
            if existing.vendor_match_type.trim().is_empty() {
                "contains".to_string()
            } else {
                existing.vendor_match_type
            }
        }
    };
    let name = match req.name {
        Some(n) if n.trim().is_empty() => {
            return Err(AppError::BadRequest("Bill name is required".to_string()));
        }
        Some(n) => n.trim().to_string(),
        None => existing.name.clone(),
    };
    let vendor_pattern = match req.vendor_pattern {
        // An explicitly empty pattern falls back to the bill name, same as on create.
        Some(p) if p.trim().is_empty() => default_bill_pattern(&match_type, &name),
        Some(p) => p.trim().to_string(),
        None if match_type == old_match_type || existing.vendor_pattern.trim().is_empty() => {
            existing.vendor_pattern
        }
        // Switching to regex without a new pattern: keep matching the same text.
        None if match_type == "regex" => {
            literal_pattern_to_regex(&old_match_type, &existing.vendor_pattern)
        }
        // A regex cannot be turned back into a literal automatically.
        None if old_match_type == "regex" => {
            return Err(AppError::BadRequest(
                "Provide vendor_pattern when changing vendor_match_type away from regex"
                    .to_string(),
            ));
        }
        None => existing.vendor_pattern,
    };
    validate_bill_pattern(&match_type, &vendor_pattern)?;

    sqlx::query(
        r#"
        UPDATE recurring_bills
        SET name = ?1, vendor_pattern = ?2, vendor_match_type = ?16, category_id = ?3, account_id = ?4,
            expected_amount_cents = ?5, offset_cents = ?6, offset_pattern = ?7, offset_label = ?8,
            frequency = ?9, due_day = ?10, autopay = ?11, is_active = ?12, notes = ?13,
            anchor_date = ?15, updated_at = datetime('now')
        WHERE id = ?14
        "#,
    )
    .bind(&name)
    .bind(&vendor_pattern)
    .bind(&cat_id)
    .bind(&acct_id)
    .bind(req.expected_amount_cents.unwrap_or(existing.expected_amount_cents))
    .bind(req.offset_cents.unwrap_or(existing.offset_cents).max(0))
    .bind(
        req.offset_pattern
            .map(|s| s.trim().to_string())
            .unwrap_or(existing.offset_pattern),
    )
    .bind(
        req.offset_label
            .map(|s| s.trim().to_string())
            .unwrap_or(existing.offset_label),
    )
    .bind(frequency)
    .bind(req.due_day.unwrap_or(existing.due_day).clamp(1, 31))
    .bind(
        req.autopay
            .map(|b| if b { 1 } else { 0 })
            .unwrap_or(existing.autopay),
    )
    .bind(
        req.is_active
            .map(|b| if b { 1 } else { 0 })
            .unwrap_or(existing.is_active),
    )
    .bind(req.notes.unwrap_or(existing.notes))
    .bind(&id)
    .bind(&anchor)
    .bind(&match_type)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, RecurringBill>("SELECT * FROM recurring_bills WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

async fn delete_bill(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM recurring_bills WHERE id = ?1",
        &id,
        "Recurring bill not found",
    )
    .await
}

#[derive(Deserialize)]
struct MarkPaidRequest {
    billing_month: Option<String>,
    amount_cents: Option<i64>,
    paid_date: Option<String>,
    /// Exact due date of the occurrence being paid (from the bills list).
    due_date: Option<String>,
}

async fn mark_bill_paid(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<MarkPaidRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let bill = sqlx::query_as::<_, RecurringBill>("SELECT * FROM recurring_bills WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Recurring bill not found".to_string()))?;

    let due_date = normalize_anchor(req.due_date.as_deref())?;
    let month = req
        .billing_month
        .filter(|m| !m.trim().is_empty())
        .or_else(|| due_date.as_ref().map(|d| d[..7].to_string()))
        .unwrap_or_else(default_current_month);
    let paid_date = normalize_anchor(req.paid_date.as_deref())?
        .unwrap_or_else(crate::date_util::today_str);
    let due_date = due_date
        .or_else(|| occurrence_due_date_for_month(&bill, &month))
        .unwrap_or_else(|| format!("{month}-{:02}", bill.due_day.clamp(1, 28)));
    let amount = req.amount_cents.unwrap_or(bill.expected_amount_cents);

    sqlx::query(
        r#"
        INSERT INTO bill_payments (id, bill_id, billing_month, due_date, paid_date, amount_cents, status)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'paid')
        ON CONFLICT(bill_id, billing_month) DO UPDATE SET
            due_date = excluded.due_date,
            paid_date = excluded.paid_date,
            amount_cents = excluded.amount_cents,
            status = 'paid'
        "#,
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&id)
    .bind(&month)
    .bind(&due_date)
    .bind(&paid_date)
    .bind(amount)
    .execute(&state.pool)
    .await?;

    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct UnmarkPaidQuery {
    month: String,
}

/// Removes a manually recorded payment for a billing month (undo "Mark Paid").
async fn unmark_bill_paid(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Query(q): Query<UnmarkPaidQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let res = sqlx::query(
        "DELETE FROM bill_payments WHERE bill_id = ?1 AND billing_month = ?2 AND status = 'paid' AND document_id IS NULL",
    )
    .bind(&id)
    .bind(q.month.trim())
    .execute(&state.pool)
    .await?;
    Ok(Json(serde_json::json!({ "ok": true, "removed": res.rows_affected() })))
}

async fn discover_bills(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<DiscoverBillsResponse>> {
    let resp = discover_recurring_bills(&state.pool).await?;
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct DismissCandidateRequest {
    fingerprint: String,
}

async fn dismiss_discovered_bill(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<DismissCandidateRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.fingerprint.trim().is_empty() {
        return Err(AppError::BadRequest("fingerprint is required".to_string()));
    }
    let dismissed_count = dismiss_fingerprint(&state.pool, req.fingerprint.trim()).await?;
    Ok(Json(serde_json::json!({ "ok": true, "dismissed_count": dismissed_count })))
}

async fn reset_dismissed_discovered_bills(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    reset_dismissed_fingerprints(&state.pool).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BulkCreateBillsRequest {
    bills: Vec<CreateBillRequest>,
}

async fn bulk_create_bills(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<BulkCreateBillsRequest>,
) -> AppResult<Json<Vec<RecurringBill>>> {
    let mut tx = state.pool.begin().await?;
    let mut created = Vec::new();
    for item in &req.bills {
        if item.name.trim().is_empty() {
            continue;
        }
        created.push(insert_bill(&mut tx, item).await?);
    }
    tx.commit().await?;
    Ok(Json(created))
}

#[derive(Deserialize)]
struct PreviewPatternRequest {
    vendor_pattern: String,
    #[serde(default = "default_match_type")]
    vendor_match_type: String,
    account_id: Option<String>,
    limit: Option<usize>,
}

#[derive(Serialize)]
struct BillPatternMatchTx {
    id: String,
    tx_date: String,
    merchant: String,
    raw_description: String,
    amount_cents: i64,
    account_id: String,
    account_name: String,
}

#[derive(Serialize)]
struct PreviewPatternResponse {
    valid: bool,
    error: Option<String>,
    matched_count: usize,
    distinct_merchants: Vec<String>,
    matches: Vec<BillPatternMatchTx>,
    /// Count of matching outflow transactions hidden only because they are flagged `is_transfer = 1`.
    skipped_transfer_count: usize,
    skipped_transfers: Vec<BillPatternMatchTx>,
}

async fn run_pattern_preview(
    pool: &sqlx::SqlitePool,
    match_type: &str,
    pattern: &str,
    account_id: Option<&str>,
    limit: usize,
) -> AppResult<PreviewPatternResponse> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Ok(PreviewPatternResponse {
            valid: false,
            error: Some("Pattern cannot be empty".to_string()),
            matched_count: 0,
            distinct_merchants: Vec::new(),
            matches: Vec::new(),
            skipped_transfer_count: 0,
            skipped_transfers: Vec::new(),
        });
    }

    let matcher = match BillVendorMatcher::new(match_type, trimmed) {
        Ok(m) => m,
        Err(err) => {
            return Ok(PreviewPatternResponse {
                valid: false,
                error: Some(err),
                matched_count: 0,
                distinct_merchants: Vec::new(),
                matches: Vec::new(),
                skipped_transfer_count: 0,
                skipped_transfers: Vec::new(),
            });
        }
    };

    let acct_filter = account_id.map(str::trim).filter(|s| !s.is_empty());
    type Row = (String, String, String, String, i64, i64, String, String);
    let rows: Vec<Row> = sqlx::query_as(
        r#"
        SELECT t.id, t.tx_date, t.merchant, t.raw_description, t.amount_cents, t.is_transfer, t.account_id, a.name
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        WHERE t.amount_cents < 0
          AND t.is_excluded = 0
          AND (?1 IS NULL OR t.account_id = ?1)
        ORDER BY t.tx_date DESC, t.created_at DESC
        "#,
    )
    .bind(acct_filter)
    .fetch_all(pool)
    .await?;

    let mut matched_count = 0usize;
    let mut distinct_merchants: Vec<String> = Vec::new();
    let mut matches: Vec<BillPatternMatchTx> = Vec::new();
    let mut skipped_transfer_count = 0usize;
    let mut skipped_transfers: Vec<BillPatternMatchTx> = Vec::new();

    for (id, tx_date, merchant, raw_description, amount_cents, is_transfer, acct_id, account_name) in
        rows
    {
        if !matcher.matches(&merchant, &raw_description) {
            continue;
        }
        if is_transfer != 0 {
            skipped_transfer_count += 1;
            if skipped_transfers.len() < 10 {
                skipped_transfers.push(BillPatternMatchTx {
                    id,
                    tx_date,
                    merchant,
                    raw_description,
                    amount_cents,
                    account_id: acct_id,
                    account_name,
                });
            }
            continue;
        }
        matched_count += 1;
        if !distinct_merchants
            .iter()
            .any(|m| m.eq_ignore_ascii_case(&merchant))
            && distinct_merchants.len() < 20
        {
            distinct_merchants.push(merchant.clone());
        }
        if matches.len() < limit {
            matches.push(BillPatternMatchTx {
                id,
                tx_date,
                merchant,
                raw_description,
                amount_cents,
                account_id: acct_id,
                account_name,
            });
        }
    }

    Ok(PreviewPatternResponse {
        valid: true,
        error: None,
        matched_count,
        distinct_merchants,
        matches,
        skipped_transfer_count,
        skipped_transfers,
    })
}

async fn preview_bill_pattern(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<PreviewPatternRequest>,
) -> AppResult<Json<PreviewPatternResponse>> {
    let match_type = validate_bill_match_type(&req.vendor_match_type)?;
    let limit = req.limit.unwrap_or(25).clamp(1, 100);
    let resp = run_pattern_preview(
        &state.pool,
        &match_type,
        &req.vendor_pattern,
        req.account_id.as_deref(),
        limit,
    )
    .await?;
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct GeneratePatternRequest {
    transaction_ids: Vec<String>,
    account_id: Option<String>,
}

#[derive(Serialize)]
struct GeneratePatternResponse {
    pattern: String,
    vendor_match_type: String,
    branches: Vec<String>,
    selected_count: usize,
    preview: PreviewPatternResponse,
}

async fn generate_bill_pattern(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<GeneratePatternRequest>,
) -> AppResult<Json<GeneratePatternResponse>> {
    let mut unique_ids: Vec<String> = Vec::new();
    for raw in &req.transaction_ids {
        let id = raw.trim();
        if !id.is_empty() && !unique_ids.iter().any(|existing| existing == id) {
            unique_ids.push(id.to_string());
        }
    }
    if unique_ids.is_empty() {
        return Err(AppError::BadRequest(
            "Select at least one transaction to generate a pattern".to_string(),
        ));
    }

    let mut sources: Vec<PatternSourceTx> = Vec::with_capacity(unique_ids.len());
    for id in &unique_ids {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT merchant, raw_description FROM transactions WHERE id = ?1")
                .bind(id)
                .fetch_optional(&state.pool)
                .await?;
        if let Some((merchant, raw_description)) = row {
            sources.push(PatternSourceTx {
                merchant,
                raw_description,
            });
        }
    }
    if sources.is_empty() {
        return Err(AppError::NotFound(
            "No matching transactions found for the provided IDs".to_string(),
        ));
    }

    let generated = generate_regex_from_transactions(&sources);
    let preview = run_pattern_preview(
        &state.pool,
        &generated.match_type,
        &generated.pattern,
        req.account_id.as_deref(),
        25,
    )
    .await?;

    Ok(Json(GeneratePatternResponse {
        pattern: generated.pattern,
        vendor_match_type: generated.match_type,
        branches: generated.branches,
        selected_count: sources.len(),
        preview,
    }))
}
