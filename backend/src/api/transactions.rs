use std::collections::{BTreeMap, HashMap};

use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use regex::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::services::analytics::cashflow::{
    split_cash_flow, CASHFLOW_JOIN, INCOME_CENTS, SPENDING_CENTS,
};
use crate::db::models::{Category, TransactionExpanded};
use crate::error::{AppError, AppResult};
use crate::rules::{
    classify_purchase_description, load_compiled_rules, merchant_memory_key,
    merchants_match_for_propagation, train_memory_with_notes,
};
use crate::services::bill_patterns::compile_bill_regex;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_transactions).post(create_transaction))
        .route("/summary", get(transactions_summary))
        .route("/bulk", post(bulk_update_transactions))
        .route("/{id}", patch(update_transaction).delete(delete_transaction))
}

#[derive(Deserialize)]
struct TxFilterQuery {
    search: Option<String>,
    search_regex: Option<bool>,
    merchant: Option<String>,
    account_id: Option<String>,
    category_id: Option<String>,
    document_id: Option<String>,
    has_document: Option<bool>,
    month: Option<String>, // YYYY-MM
    from_date: Option<String>,
    to_date: Option<String>,
    direction: Option<String>, // "expense" | "income" | "all"
    include_transfers: Option<bool>,
    include_excluded: Option<bool>,
    min_amount_cents: Option<i64>,
    max_amount_cents: Option<i64>,
    sort_by: Option<String>, // "date_desc" | "date_asc" | "amount_desc" | "amount_asc"
    limit: Option<i64>,
    offset: Option<i64>,
}

struct NormalizedTxFilter {
    account_id: Option<String>,
    uncategorized_only: bool,
    category_id: Option<String>,
    document_id: Option<String>,
    has_document_code: i32,
    month: Option<String>,
    from_date: Option<String>,
    to_date: Option<String>,
    include_transfers: bool,
    include_excluded: bool,
    direction_code: i32,
    merchant: Option<String>,
    search_like: Option<String>,
    search_regex: Option<Regex>,
    min_amount_cents: Option<i64>,
    max_amount_cents: Option<i64>,
    sort_order: &'static str,
}

fn trim_non_empty(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

impl NormalizedTxFilter {
    fn from_query(q: &TxFilterQuery) -> AppResult<Self> {
        let include_transfers = q.include_transfers.unwrap_or(true);
        let include_excluded = q.include_excluded.unwrap_or(true);

        let account_id = trim_non_empty(q.account_id.as_deref());
        let raw_cat = trim_non_empty(q.category_id.as_deref());
        let uncategorized_only = raw_cat.as_deref() == Some("__uncategorized__");
        let category_id = if uncategorized_only { None } else { raw_cat };
        let raw_doc = trim_non_empty(q.document_id.as_deref());
        let (document_id, has_document_code) = if raw_doc.as_deref() == Some("__none__") {
            (None, -1)
        } else {
            let code = match q.has_document {
                Some(true) => 1,
                Some(false) => -1,
                None => 0,
            };
            (raw_doc, code)
        };
        let month = trim_non_empty(q.month.as_deref());
        let from_date = trim_non_empty(q.from_date.as_deref());
        let to_date = trim_non_empty(q.to_date.as_deref());
        let merchant = trim_non_empty(q.merchant.as_deref());
        let raw_search = trim_non_empty(q.search.as_deref());
        let (search_like, search_regex) = match (raw_search, q.search_regex.unwrap_or(false)) {
            (Some(s), true) => {
                let re = compile_bill_regex(&s).map_err(|err| {
                    AppError::BadRequest(format!("Invalid search regex: {err}"))
                })?;
                (None, Some(re))
            }
            (Some(s), false) => (Some(format!("%{s}%")), None),
            (None, _) => (None, None),
        };

        let direction_code: i32 = match q
            .direction
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            None | Some("") | Some("all") => 0,
            Some("expense") | Some("outflow") => -1,
            Some("income") | Some("inflow") => 1,
            Some(other) => {
                return Err(AppError::BadRequest(format!(
                    "Invalid direction '{other}'. Expected one of: all, expense, income"
                )));
            }
        };

        let sort_order = match q
            .sort_by
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            None | Some("") | Some("date_desc") => "t.tx_date DESC, t.created_at DESC",
            Some("date_asc") => "t.tx_date ASC, t.created_at ASC",
            Some("amount_desc") => "ABS(t.amount_cents) DESC, t.tx_date DESC",
            Some("amount_asc") => "ABS(t.amount_cents) ASC, t.tx_date DESC",
            Some(other) => {
                return Err(AppError::BadRequest(format!(
                    "Invalid sort_by '{other}'. Expected one of: date_desc, date_asc, amount_desc, amount_asc"
                )));
            }
        };

        Ok(Self {
            account_id,
            uncategorized_only,
            category_id,
            document_id,
            has_document_code,
            month,
            from_date,
            to_date,
            include_transfers,
            include_excluded,
            direction_code,
            merchant,
            search_like,
            search_regex,
            min_amount_cents: q.min_amount_cents.map(i64::abs),
            max_amount_cents: q.max_amount_cents.map(i64::abs),
            sort_order,
        })
    }
}

#[derive(Serialize)]
struct TransactionsPage {
    items: Vec<TransactionExpanded>,
    total: i64,
    total_inflow_cents: i64,
    total_outflow_cents: i64,
    missing_document_count: i64,
}

#[derive(Serialize)]
struct TransactionMonthlyBucket {
    month: String,
    income_cents: i64,
    spending_cents: i64,
    net_cents: i64,
    count: i64,
}

#[derive(Serialize)]
struct TransactionCategoryBucket {
    category_id: Option<String>,
    category_name: String,
    color: String,
    spent_cents: i64,
    income_cents: i64,
    net_cents: i64,
    count: i64,
}

#[derive(Serialize)]
struct TransactionMerchantBucket {
    merchant: String,
    spent_cents: i64,
    income_cents: i64,
    net_cents: i64,
    count: i64,
}

#[derive(Serialize)]
struct TransactionsSummaryResponse {
    total: i64,
    total_inflow_cents: i64,
    total_outflow_cents: i64,
    by_month: Vec<TransactionMonthlyBucket>,
    by_category: Vec<TransactionCategoryBucket>,
    by_merchant: Vec<TransactionMerchantBucket>,
}

/// Transfer link and mortgage split columns for [`TransactionExpanded`]; needs [`TRANSFER_JOIN`].
const TRANSFER_COLUMNS: &str = "tr.id AS transfer_id, tr.kind AS transfer_kind, \
    ca.id AS transfer_counterparty_account_id, ca.name AS transfer_counterparty_account_name, \
    CASE WHEN tr.from_tx_id = t.id THEN tr.to_tx_id ELSE tr.from_tx_id END AS transfer_counterpart_tx_id, \
    mps.principal_cents AS mortgage_principal_cents, mps.interest_cents AS mortgage_interest_cents, \
    mps.escrow_cents AS mortgage_escrow_cents";

/// A transaction is at most one leg of one transfer (see migration 0010).
const TRANSFER_JOIN: &str = "LEFT JOIN transfers tr ON tr.from_tx_id = t.id OR tr.to_tx_id = t.id \
    LEFT JOIN accounts ca ON ca.id = CASE WHEN tr.from_tx_id = t.id THEN tr.to_account_id ELSE tr.from_account_id END \
    LEFT JOIN mortgage_payment_splits mps ON mps.transaction_id = t.id";

const TX_FILTER_WHERE: &str = r#"
        WHERE (?1 IS NULL OR t.account_id = ?1)
          AND (?2 = 0 OR t.category_id IS NULL)
          AND (?3 IS NULL OR t.category_id = ?3)
          AND (?4 IS NULL OR substr(t.tx_date, 1, 7) = ?4)
          AND (?5 IS NULL OR t.tx_date >= ?5)
          AND (?6 IS NULL OR t.tx_date <= ?6)
          AND (?7 = 1 OR t.is_transfer = 0)
          AND (?8 = 1 OR t.is_excluded = 0)
          AND (?9 = 0 OR (?9 < 0 AND t.amount_cents < 0) OR (?9 > 0 AND t.amount_cents > 0))
          AND (?10 IS NULL OR t.merchant = ?10)
          AND (?11 IS NULL OR t.merchant LIKE ?11 OR t.raw_description LIKE ?11 OR t.notes LIKE ?11)
          AND (?12 IS NULL OR ABS(t.amount_cents) >= ?12)
          AND (?13 IS NULL OR ABS(t.amount_cents) <= ?13)
          AND (?14 IS NULL OR t.document_id = ?14)
          AND (?15 = 0 OR (?15 > 0 AND t.document_id IS NOT NULL) OR (?15 < 0 AND t.document_id IS NULL))
"#;

fn bind_tx_filter<'q, O>(
    query: sqlx::query::QueryAs<'q, sqlx::Sqlite, O, sqlx::sqlite::SqliteArguments<'q>>,
    f: &'q NormalizedTxFilter,
) -> sqlx::query::QueryAs<'q, sqlx::Sqlite, O, sqlx::sqlite::SqliteArguments<'q>> {
    query
        .bind(&f.account_id)
        .bind(if f.uncategorized_only { 1 } else { 0 })
        .bind(&f.category_id)
        .bind(&f.month)
        .bind(&f.from_date)
        .bind(&f.to_date)
        .bind(if f.include_transfers { 1 } else { 0 })
        .bind(if f.include_excluded { 1 } else { 0 })
        .bind(f.direction_code)
        .bind(&f.merchant)
        .bind(&f.search_like)
        .bind(f.min_amount_cents)
        .bind(f.max_amount_cents)
        .bind(&f.document_id)
        .bind(f.has_document_code)
}

async fn list_transactions(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<TxFilterQuery>,
) -> AppResult<Json<TransactionsPage>> {
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let f = NormalizedTxFilter::from_query(&q)?;

    if let Some(ref re) = f.search_regex {
        let list_sql = format!(
            r#"
            SELECT
                t.id, t.account_id, a.name AS account_name, a.account_type,
                t.tx_date, t.post_date, t.merchant, t.raw_description, t.amount_cents,
                t.category_id, c.name AS category_name, c.color AS category_color,
                t.is_transfer, {TRANSFER_COLUMNS}, t.is_pending, t.is_excluded,
                t.notes, t.tags_json, t.document_id, d.original_filename AS document_filename,
                t.bill_id, t.created_at
            FROM transactions t
            JOIN accounts a ON a.id = t.account_id
            LEFT JOIN categories c ON c.id = t.category_id
            LEFT JOIN documents d ON d.id = t.document_id
            {TRANSFER_JOIN}
            {TX_FILTER_WHERE}
            ORDER BY {sort}
            "#,
            sort = f.sort_order
        );
        let all_rows = bind_tx_filter(sqlx::query_as::<_, TransactionExpanded>(&list_sql), &f)
            .fetch_all(&state.pool)
            .await?;

        let mut matched: Vec<TransactionExpanded> = Vec::new();
        let mut total_inflow = 0i64;
        let mut total_outflow = 0i64;
        let mut missing_document_count = 0i64;
        for row in all_rows {
            if !(re.is_match(&row.merchant)
                || re.is_match(&row.raw_description)
                || re.is_match(&row.notes))
            {
                continue;
            }
            if row.document_id.is_none() {
                missing_document_count += 1;
            }
            if row.is_transfer == 0 {
                if row.amount_cents > 0 {
                    total_inflow += row.amount_cents;
                } else if row.amount_cents < 0 {
                    total_outflow += -row.amount_cents;
                }
            }
            matched.push(row);
        }
        let total = matched.len() as i64;
        let items: Vec<TransactionExpanded> = matched
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect();
        return Ok(Json(TransactionsPage {
            items,
            total,
            total_inflow_cents: total_inflow,
            total_outflow_cents: total_outflow,
            missing_document_count,
        }));
    }

    let list_sql = format!(
        r#"
        SELECT
            t.id, t.account_id, a.name AS account_name, a.account_type,
            t.tx_date, t.post_date, t.merchant, t.raw_description, t.amount_cents,
            t.category_id, c.name AS category_name, c.color AS category_color,
            t.is_transfer, {TRANSFER_COLUMNS}, t.is_pending, t.is_excluded,
            t.notes, t.tags_json, t.document_id, d.original_filename AS document_filename,
            t.bill_id, t.created_at
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN documents d ON d.id = t.document_id
            {TRANSFER_JOIN}
        {TX_FILTER_WHERE}
        ORDER BY {sort}
        LIMIT ?16 OFFSET ?17
        "#,
        sort = f.sort_order
    );

    let rows = bind_tx_filter(sqlx::query_as::<_, TransactionExpanded>(&list_sql), &f)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;

    let totals_sql = format!(
        r#"
        SELECT
            COUNT(*),
            COALESCE(SUM(CASE WHEN t.amount_cents > 0 AND t.is_transfer = 0 THEN t.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN t.amount_cents < 0 AND t.is_transfer = 0 THEN -t.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN t.document_id IS NULL THEN 1 ELSE 0 END), 0)
        FROM transactions t
        {TX_FILTER_WHERE}
        "#
    );

    let (total, total_inflow, total_outflow, missing_document_count): (i64, i64, i64, i64) =
        bind_tx_filter(sqlx::query_as(&totals_sql), &f)
            .fetch_one(&state.pool)
            .await?;

    Ok(Json(TransactionsPage {
        items: rows,
        total,
        total_inflow_cents: total_inflow,
        total_outflow_cents: total_outflow,
        missing_document_count,
    }))
}

async fn transactions_summary(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<TxFilterQuery>,
) -> AppResult<Json<TransactionsSummaryResponse>> {
    let f = NormalizedTxFilter::from_query(&q)?;

    if let Some(ref re) = f.search_regex {
        type SummaryRow = (
            String,
            String,
            String,
            String,
            i64,
            i64,
            Option<String>,
            String,
            String,
            Option<String>,
            Option<String>,
            i64,
        );
        let sql = format!(
            r#"
            SELECT
                t.tx_date, t.merchant, t.raw_description, t.notes,
                t.amount_cents, t.is_transfer,
                t.category_id, COALESCE(c.name, 'Uncategorized'), COALESCE(c.color, '#64748b'),
                c.kind, c.name, COALESCE(mps.principal_cents, 0)
            FROM transactions t
            {CASHFLOW_JOIN}
            {TX_FILTER_WHERE}
            "#
        );
        let rows: Vec<SummaryRow> = bind_tx_filter(sqlx::query_as(&sql), &f)
            .fetch_all(&state.pool)
            .await?;

        type CatKey = (Option<String>, String, String);
        type BucketTotals = (i64, i64, i64);
        let mut total = 0i64;
        let mut total_inflow = 0i64;
        let mut total_outflow = 0i64;
        let mut monthly: BTreeMap<String, BucketTotals> = BTreeMap::new();
        let mut cats: HashMap<CatKey, BucketTotals> = HashMap::new();
        let mut merchants: HashMap<String, BucketTotals> = HashMap::new();

        for (
            tx_date,
            merchant,
            raw_desc,
            notes,
            amt,
            is_transfer,
            cat_id,
            cat_name,
            cat_color,
            cat_kind,
            raw_cat_name,
            principal,
        ) in rows
        {
            if !(re.is_match(&merchant) || re.is_match(&raw_desc) || re.is_match(&notes)) {
                continue;
            }
            total += 1;
            if is_transfer == 0 {
                // Raw cash-flow totals stay sign-based ("Inflow" / "Outflow").
                if amt > 0 {
                    total_inflow += amt;
                } else {
                    total_outflow += -amt;
                }
            }
            // Income/spending buckets net refunds against spending.
            let (inc, out) = if is_transfer == 0 {
                let split =
                    split_cash_flow(amt, cat_kind.as_deref(), raw_cat_name.as_deref(), principal);
                (split.income_cents, split.spending_cents)
            } else {
                (0, 0)
            };

            let ym = tx_date.get(..7).unwrap_or(&tx_date).to_string();
            let m = monthly.entry(ym).or_default();
            m.0 += inc;
            m.1 += out;
            m.2 += 1;

            let c = cats.entry((cat_id, cat_name, cat_color)).or_default();
            c.0 += out;
            c.1 += inc;
            c.2 += 1;

            let mer = merchants.entry(merchant).or_default();
            mer.0 += out;
            mer.1 += inc;
            mer.2 += 1;
        }

        let by_month = monthly
            .into_iter()
            .map(|(month, (income_cents, spending_cents, count))| TransactionMonthlyBucket {
                month,
                income_cents,
                spending_cents,
                net_cents: income_cents - spending_cents,
                count,
            })
            .collect();

        let mut by_category: Vec<TransactionCategoryBucket> = cats
            .into_iter()
            .map(
                |((category_id, category_name, color), (spent_cents, income_cents, count))| {
                    TransactionCategoryBucket {
                        category_id,
                        category_name,
                        color,
                        spent_cents,
                        income_cents,
                        net_cents: income_cents - spent_cents,
                        count,
                    }
                },
            )
            .collect();
        by_category.sort_by(|a, b| {
            b.spent_cents
                .cmp(&a.spent_cents)
                .then_with(|| b.income_cents.cmp(&a.income_cents))
        });
        by_category.truncate(12);

        let mut by_merchant: Vec<TransactionMerchantBucket> = merchants
            .into_iter()
            .map(|(merchant, (spent_cents, income_cents, count))| TransactionMerchantBucket {
                merchant,
                spent_cents,
                income_cents,
                net_cents: income_cents - spent_cents,
                count,
            })
            .collect();
        by_merchant.sort_by(|a, b| {
            b.spent_cents
                .cmp(&a.spent_cents)
                .then_with(|| b.income_cents.cmp(&a.income_cents))
        });
        by_merchant.truncate(12);

        return Ok(Json(TransactionsSummaryResponse {
            total,
            total_inflow_cents: total_inflow,
            total_outflow_cents: total_outflow,
            by_month,
            by_category,
            by_merchant,
        }));
    }

    let totals_sql = format!(
        r#"
        SELECT
            COUNT(*),
            COALESCE(SUM(CASE WHEN t.amount_cents > 0 AND t.is_transfer = 0 THEN t.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN t.amount_cents < 0 AND t.is_transfer = 0 THEN -t.amount_cents ELSE 0 END), 0)
        FROM transactions t
        {TX_FILTER_WHERE}
        "#
    );
    let (total, total_inflow, total_outflow): (i64, i64, i64) =
        bind_tx_filter(sqlx::query_as(&totals_sql), &f)
            .fetch_one(&state.pool)
            .await?;

    let monthly_sql = format!(
        r#"
        SELECT
            substr(t.tx_date, 1, 7) AS month,
            COALESCE(SUM(CASE WHEN t.is_transfer = 0 THEN {INCOME_CENTS} ELSE 0 END), 0) AS income_cents,
            COALESCE(SUM(CASE WHEN t.is_transfer = 0 THEN {SPENDING_CENTS} ELSE 0 END), 0) AS spending_cents,
            COUNT(*) AS cnt
        FROM transactions t
        {CASHFLOW_JOIN}
        {TX_FILTER_WHERE}
        GROUP BY substr(t.tx_date, 1, 7)
        ORDER BY month ASC
        "#
    );
    let monthly_rows: Vec<(String, i64, i64, i64)> =
        bind_tx_filter(sqlx::query_as(&monthly_sql), &f)
            .fetch_all(&state.pool)
            .await?;
    let by_month = monthly_rows
        .into_iter()
        .map(|(month, income_cents, spending_cents, count)| TransactionMonthlyBucket {
            month,
            income_cents,
            spending_cents,
            net_cents: income_cents - spending_cents,
            count,
        })
        .collect();

    let cat_sql = format!(
        r#"
        SELECT
            t.category_id,
            COALESCE(c.name, 'Uncategorized') AS category_name,
            COALESCE(c.color, '#64748b') AS color,
            COALESCE(SUM(CASE WHEN t.is_transfer = 0 THEN {SPENDING_CENTS} ELSE 0 END), 0) AS spent_cents,
            COALESCE(SUM(CASE WHEN t.is_transfer = 0 THEN {INCOME_CENTS} ELSE 0 END), 0) AS income_cents,
            COUNT(*) AS cnt
        FROM transactions t
        {CASHFLOW_JOIN}
        {TX_FILTER_WHERE}
        GROUP BY t.category_id, COALESCE(c.name, 'Uncategorized'), COALESCE(c.color, '#64748b')
        ORDER BY spent_cents DESC, income_cents DESC
        LIMIT 12
        "#
    );
    let cat_rows: Vec<(Option<String>, String, String, i64, i64, i64)> =
        bind_tx_filter(sqlx::query_as(&cat_sql), &f)
            .fetch_all(&state.pool)
            .await?;
    let by_category = cat_rows
        .into_iter()
        .map(
            |(category_id, category_name, color, spent_cents, income_cents, count)| {
                TransactionCategoryBucket {
                    category_id,
                    category_name,
                    color,
                    spent_cents,
                    income_cents,
                    net_cents: income_cents - spent_cents,
                    count,
                }
            },
        )
        .collect();

    let merchant_sql = format!(
        r#"
        SELECT
            t.merchant,
            COALESCE(SUM(CASE WHEN t.is_transfer = 0 THEN {SPENDING_CENTS} ELSE 0 END), 0) AS spent_cents,
            COALESCE(SUM(CASE WHEN t.is_transfer = 0 THEN {INCOME_CENTS} ELSE 0 END), 0) AS income_cents,
            COUNT(*) AS cnt
        FROM transactions t
        {CASHFLOW_JOIN}
        {TX_FILTER_WHERE}
        GROUP BY t.merchant
        ORDER BY spent_cents DESC, income_cents DESC
        LIMIT 12
        "#
    );
    let merchant_rows: Vec<(String, i64, i64, i64)> =
        bind_tx_filter(sqlx::query_as(&merchant_sql), &f)
            .fetch_all(&state.pool)
            .await?;
    let by_merchant = merchant_rows
        .into_iter()
        .map(
            |(merchant, spent_cents, income_cents, count)| TransactionMerchantBucket {
                merchant,
                spent_cents,
                income_cents,
                net_cents: income_cents - spent_cents,
                count,
            },
        )
        .collect();

    Ok(Json(TransactionsSummaryResponse {
        total,
        total_inflow_cents: total_inflow,
        total_outflow_cents: total_outflow,
        by_month,
        by_category,
        by_merchant,
    }))
}

#[derive(Deserialize)]
struct CreateTxRequest {
    account_id: String,
    tx_date: String,
    merchant: String,
    #[serde(default)]
    raw_description: String,
    amount_cents: i64,
    category_id: Option<String>,
    #[serde(default)]
    is_transfer: bool,
    #[serde(default)]
    notes: String,
}

async fn create_transaction(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateTxRequest>,
) -> AppResult<Json<TransactionExpanded>> {
    let raw_desc = if req.raw_description.trim().is_empty() {
        req.merchant.clone()
    } else {
        req.raw_description.clone()
    };

    let mut category_id = req.category_id;
    let mut is_transfer = req.is_transfer;

    if category_id.is_none() {
        let categories =
            sqlx::query_as::<_, Category>("SELECT * FROM categories ORDER BY sort_order ASC")
                .fetch_all(&state.pool)
                .await?;
        let rules = load_compiled_rules(&state.pool).await?;
        let mem = train_memory_with_notes(&state.pool).await?;
        let classified = classify_purchase_description(
            &req.notes,
            &req.merchant,
            Some(req.amount_cents),
            &categories,
            &rules,
            &mem,
        );
        if classified.category_id.is_some() {
            category_id = classified.category_id;
            if !is_transfer && classified.is_transfer {
                is_transfer = true;
            }
        }
    }

    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO transactions (
            id, account_id, tx_date, merchant, raw_description,
            amount_cents, category_id, is_transfer, notes
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        "#,
    )
    .bind(&id)
    .bind(&req.account_id)
    .bind(&req.tx_date)
    .bind(req.merchant.trim())
    .bind(&raw_desc)
    .bind(req.amount_cents)
    .bind(&category_id)
    .bind(if is_transfer { 1 } else { 0 })
    .bind(&req.notes)
    .execute(&state.pool)
    .await?;

    crate::services::mortgage_splits::rebuild(&state.pool).await?;
    let row = fetch_expanded_tx(&state.pool, &id).await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct UpdateTxRequest {
    tx_date: Option<String>,
    merchant: Option<String>,
    amount_cents: Option<i64>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    category_id: Option<Option<String>>,
    is_transfer: Option<bool>,
    is_excluded: Option<bool>,
    notes: Option<String>,
    /// When true and `notes` is provided, automatically classify category & transfer flag from the description.
    #[serde(default)]
    auto_classify: bool,
    /// When true, immediately apply the updated category/transfer flag to all other transactions matching this merchant.
    #[serde(default)]
    apply_to_similar: bool,
    /// When true, also create/update a deterministic contains rule for this merchant's canonical key.
    #[serde(default)]
    create_rule: bool,
}

#[derive(Serialize)]
struct SimilarTxMatchSummary {
    merchant_pattern: String,
    matching_ids: Vec<String>,
    uncategorized_ids: Vec<String>,
    other_count: usize,
    uncategorized_count: usize,
}

#[derive(Serialize)]
struct UpdateTransactionResponse {
    #[serde(flatten)]
    transaction: TransactionExpanded,
    similar_applied_count: usize,
    similar_matches: Option<SimilarTxMatchSummary>,
}

async fn update_transaction(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateTxRequest>,
) -> AppResult<Json<UpdateTransactionResponse>> {
    let existing = fetch_expanded_tx(&state.pool, &id).await?;
    let prev_cat_id = existing.category_id.clone();
    let prev_is_transfer = existing.is_transfer;
    let raw_description = existing.raw_description.clone();

    let new_merchant = req.merchant.unwrap_or(existing.merchant);
    let new_amount = req.amount_cents.unwrap_or(existing.amount_cents);
    let new_notes = req.notes.unwrap_or(existing.notes);

    let mut cat_id = match req.category_id {
        Some(v) => v.filter(|s| !s.trim().is_empty()),
        None => existing.category_id,
    };
    let mut is_transfer = req
        .is_transfer
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(existing.is_transfer);

    if req.auto_classify && !new_notes.trim().is_empty() {
        let categories =
            sqlx::query_as::<_, Category>("SELECT * FROM categories ORDER BY sort_order ASC")
                .fetch_all(&state.pool)
                .await?;
        let rules = load_compiled_rules(&state.pool).await?;
        let mem = train_memory_with_notes(&state.pool).await?;
        let classified = classify_purchase_description(
            &new_notes,
            &new_merchant,
            Some(new_amount),
            &categories,
            &rules,
            &mem,
        );
        if classified.category_id.is_some() {
            cat_id = classified.category_id;
            is_transfer = if classified.is_transfer { 1 } else { 0 };
        }
    }

    sqlx::query(
        r#"
        UPDATE transactions
        SET tx_date = ?1, merchant = ?2, amount_cents = ?3, category_id = ?4,
            is_transfer = ?5, is_excluded = ?6, notes = ?7, updated_at = datetime('now')
        WHERE id = ?8
        "#,
    )
    .bind(req.tx_date.unwrap_or(existing.tx_date))
    .bind(&new_merchant)
    .bind(new_amount)
    .bind(&cat_id)
    .bind(is_transfer)
    .bind(
        req.is_excluded
            .map(|b| if b { 1 } else { 0 })
            .unwrap_or(existing.is_excluded),
    )
    .bind(&new_notes)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let category_changed = cat_id != prev_cat_id;
    let transfer_changed = is_transfer != prev_is_transfer;

    let mut merchant_key = merchant_memory_key(&new_merchant);
    if merchant_key.len() < 3 {
        merchant_key = merchant_memory_key(&raw_description);
    }

    let mut similar_applied_count = 0usize;
    let mut similar_matches: Option<SimilarTxMatchSummary> = None;

    if (category_changed || transfer_changed || req.apply_to_similar) && merchant_key.len() >= 3 {
        let uncat_id: Option<(String,)> =
            sqlx::query_as("SELECT id FROM categories WHERE name = 'Uncategorized'")
                .fetch_optional(&state.pool)
                .await?;
        let uncat_id = uncat_id.map(|r| r.0);

        let siblings: Vec<(String, String, String, Option<String>, i64)> = sqlx::query_as(
            "SELECT id, merchant, raw_description, category_id, is_transfer FROM transactions WHERE id != ?1",
        )
        .bind(&id)
        .fetch_all(&state.pool)
        .await?;

        let mut matching_ids = Vec::new();
        let mut uncategorized_ids = Vec::new();

        for (sid, s_merchant, s_raw, s_cat, s_xfer) in siblings {
            if !merchants_match_for_propagation(&merchant_key, &s_merchant, &s_raw) {
                continue;
            }
            if s_cat == cat_id && s_xfer == is_transfer {
                continue;
            }
            let is_uncat = s_cat.is_none() || s_cat.as_deref() == uncat_id.as_deref();
            if is_uncat {
                uncategorized_ids.push(sid.clone());
            }
            matching_ids.push(sid);
        }

        if req.apply_to_similar && !matching_ids.is_empty() {
            let mut tx = state.pool.begin().await?;
            for sid in &matching_ids {
                sqlx::query(
                    "UPDATE transactions SET category_id = ?1, is_transfer = ?2, updated_at = datetime('now') WHERE id = ?3",
                )
                .bind(&cat_id)
                .bind(is_transfer)
                .bind(sid)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            similar_applied_count = matching_ids.len();
        } else if !matching_ids.is_empty() {
            let other_count = matching_ids.len();
            let uncategorized_count = uncategorized_ids.len();
            similar_matches = Some(SimilarTxMatchSummary {
                merchant_pattern: merchant_key.clone(),
                matching_ids,
                uncategorized_ids,
                other_count,
                uncategorized_count,
            });
        }
    }

    if req.create_rule && merchant_key.len() >= 3 && (cat_id.is_some() || is_transfer == 1) {
        let existing_rule: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM categorization_rules WHERE match_type = 'contains' AND lower(match_pattern) = ?1 LIMIT 1",
        )
        .bind(&merchant_key)
        .fetch_optional(&state.pool)
        .await?;

        let transfer_override = if is_transfer == 1 { Some(1i64) } else { None };
        if let Some((rule_id,)) = existing_rule {
            sqlx::query(
                "UPDATE categorization_rules SET set_category_id = ?1, set_is_transfer = ?2, is_active = 1 WHERE id = ?3",
            )
            .bind(&cat_id)
            .bind(transfer_override)
            .bind(&rule_id)
            .execute(&state.pool)
            .await?;
        } else {
            let rule_id = Uuid::new_v4().to_string();
            let rule_name = format!("Merchant: {}", crate::rules::normalize_merchant_name(&merchant_key));
            sqlx::query(
                r#"
                INSERT INTO categorization_rules (
                    id, name, priority, match_field, match_type, match_pattern,
                    set_category_id, set_is_transfer, is_active
                )
                VALUES (?1, ?2, 35, 'any', 'contains', ?3, ?4, ?5, 1)
                "#,
            )
            .bind(&rule_id)
            .bind(&rule_name)
            .bind(&merchant_key)
            .bind(&cat_id)
            .bind(transfer_override)
            .execute(&state.pool)
            .await?;
        }
    }

    // A changed date, amount, transfer flag or exclusion can change which payment a
    // mortgage statement matches.
    crate::services::mortgage_splits::rebuild(&state.pool).await?;

    Ok(Json(UpdateTransactionResponse {
        transaction: fetch_expanded_tx(&state.pool, &id).await?,
        similar_applied_count,
        similar_matches,
    }))
}

#[derive(Deserialize)]
struct BulkUpdateRequest {
    ids: Vec<String>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    category_id: Option<Option<String>>,
    is_transfer: Option<bool>,
    delete: Option<bool>,
}

async fn bulk_update_transactions(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<BulkUpdateRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.ids.is_empty() {
        return Ok(Json(serde_json::json!({ "updated": 0 })));
    }
    let mut tx = state.pool.begin().await?;
    let mut count = 0usize;

    for id in &req.ids {
        if req.delete.unwrap_or(false) {
            sqlx::query("DELETE FROM transactions WHERE id = ?1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            count += 1;
            continue;
        }
        if let Some(ref cat) = req.category_id {
            let clean_cat = cat.as_deref().filter(|s| !s.trim().is_empty());
            sqlx::query(
                "UPDATE transactions SET category_id = ?1, updated_at = datetime('now') WHERE id = ?2",
            )
            .bind(clean_cat)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            count += 1;
        }
        if let Some(tr) = req.is_transfer {
            sqlx::query(
                "UPDATE transactions SET is_transfer = ?1, updated_at = datetime('now') WHERE id = ?2",
            )
            .bind(if tr { 1 } else { 0 })
            .bind(id)
            .execute(&mut *tx)
            .await?;
            if req.category_id.is_none() {
                count += 1;
            }
        }
    }

    tx.commit().await?;
    crate::services::mortgage_splits::rebuild(&state.pool).await?;
    Ok(Json(serde_json::json!({ "updated": count })))
}

async fn delete_transaction(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let res = delete_row_or_not_found(
        &state.pool,
        "DELETE FROM transactions WHERE id = ?1",
        &id,
        "Transaction not found",
    )
    .await?;
    crate::services::mortgage_splits::rebuild(&state.pool).await?;
    Ok(res)
}

async fn fetch_expanded_tx(pool: &sqlx::SqlitePool, id: &str) -> AppResult<TransactionExpanded> {
    sqlx::query_as::<_, TransactionExpanded>(&format!(
        r#"
        SELECT
            t.id, t.account_id, a.name AS account_name, a.account_type,
            t.tx_date, t.post_date, t.merchant, t.raw_description, t.amount_cents,
            t.category_id, c.name AS category_name, c.color AS category_color,
            t.is_transfer, {TRANSFER_COLUMNS}, t.is_pending, t.is_excluded,
            t.notes, t.tags_json, t.document_id, d.original_filename AS document_filename,
            t.bill_id, t.created_at
        FROM transactions t
        JOIN accounts a ON a.id = t.account_id
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN documents d ON d.id = t.document_id
            {TRANSFER_JOIN}
        WHERE t.id = ?1
        "#
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Transaction not found".to_string()))
}
