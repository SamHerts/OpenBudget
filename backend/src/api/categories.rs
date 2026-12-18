use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::api::delete_row_or_not_found;
use crate::auth::AuthUser;
use crate::db::models::Category;
use crate::error::{AppError, AppResult};
use crate::services::analytics::cashflow::{CATEGORY_JOIN, IS_SPENDING, SPENDING_CENTS};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_categories).post(create_category))
        .route("/budget-suggestions", get(get_budget_suggestions))
        .route("/normalize-budgets", post(normalize_budgets))
        .route("/{id}", patch(update_category).delete(delete_category))
}

async fn list_categories(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
) -> AppResult<Json<Vec<Category>>> {
    let rows = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories ORDER BY sort_order ASC, name ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct CreateCategoryRequest {
    name: String,
    #[serde(default = "default_kind")]
    kind: String,
    #[serde(default = "default_color")]
    color: String,
    #[serde(default = "default_icon")]
    icon: String,
    monthly_budget_cents: Option<i64>,
}

fn default_kind() -> String {
    "expense".to_string()
}
fn default_color() -> String {
    "#6366f1".to_string()
}
fn default_icon() -> String {
    "tag".to_string()
}

async fn create_category(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<CreateCategoryRequest>,
) -> AppResult<Json<Category>> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Category name is required".to_string()));
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        r#"
        INSERT INTO categories (id, name, kind, color, icon, monthly_budget_cents, sort_order)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 150)
        "#,
    )
    .bind(&id)
    .bind(name)
    .bind(&req.kind)
    .bind(&req.color)
    .bind(&req.icon)
    .bind(req.monthly_budget_cents)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, Category>("SELECT * FROM categories WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct UpdateCategoryRequest {
    name: Option<String>,
    kind: Option<String>,
    color: Option<String>,
    icon: Option<String>,
    #[serde(default, deserialize_with = "crate::api::deserialize_double_option")]
    monthly_budget_cents: Option<Option<i64>>,
}

async fn update_category(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateCategoryRequest>,
) -> AppResult<Json<Category>> {
    let existing = sqlx::query_as::<_, Category>("SELECT * FROM categories WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Category not found".to_string()))?;

    let budget = match req.monthly_budget_cents {
        Some(v) => v,
        None => existing.monthly_budget_cents,
    };

    sqlx::query(
        "UPDATE categories SET name = ?1, kind = ?2, color = ?3, icon = ?4, monthly_budget_cents = ?5 WHERE id = ?6",
    )
    .bind(req.name.unwrap_or(existing.name))
    .bind(req.kind.unwrap_or(existing.kind))
    .bind(req.color.unwrap_or(existing.color))
    .bind(req.icon.unwrap_or(existing.icon))
    .bind(budget)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let row = sqlx::query_as::<_, Category>("SELECT * FROM categories WHERE id = ?1")
        .bind(&id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(row))
}

async fn delete_category(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let existing = sqlx::query_as::<_, Category>("SELECT * FROM categories WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?;
    if let Some(c) = existing
        && c.is_system == 1
    {
        return Err(AppError::BadRequest(
            "System categories cannot be deleted".to_string(),
        ));
    }
    delete_row_or_not_found(
        &state.pool,
        "DELETE FROM categories WHERE id = ?1",
        &id,
        "Category not found",
    )
    .await
}

// ── Budget Normalization Based on Previous Months ────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalizeMethod {
    Average,
    Median,
}

impl NormalizeMethod {
    fn parse(raw: Option<&str>) -> AppResult<Self> {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("average") | Some("mean") => Ok(Self::Average),
            Some("median") => Ok(Self::Median),
            Some(other) => Err(AppError::BadRequest(format!(
                "Unsupported normalization method '{other}'. Expected 'average' or 'median'."
            ))),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Average => "average",
            Self::Median => "median",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CategoryBudgetSuggestion {
    pub category_id: String,
    pub category_name: String,
    pub current_budget_cents: Option<i64>,
    pub suggested_budget_cents: Option<i64>,
    pub avg_monthly_cents: i64,
    pub median_monthly_cents: i64,
    pub min_monthly_cents: i64,
    pub max_monthly_cents: i64,
    pub latest_month_cents: i64,
    pub total_spent_cents: i64,
    pub months_evaluated: i32,
    pub months_with_spend: i32,
}

#[derive(Debug, Serialize)]
pub struct BudgetSuggestionsResponse {
    pub months_requested: i32,
    pub months_evaluated: i32,
    pub method: String,
    pub round_to_cents: i64,
    pub buffer_pct: f64,
    pub window_start_month: Option<String>,
    pub window_end_month: Option<String>,
    pub suggestions: Vec<CategoryBudgetSuggestion>,
}

#[derive(Deserialize)]
struct BudgetSuggestionsQuery {
    months: Option<i32>,
    method: Option<String>,
    round_to_cents: Option<i64>,
    buffer_pct: Option<f64>,
}

#[derive(Deserialize)]
struct NormalizeBudgetsRequest {
    category_ids: Option<Vec<String>>,
    months: Option<i32>,
    method: Option<String>,
    round_to_cents: Option<i64>,
    buffer_pct: Option<f64>,
}

#[derive(Serialize)]
struct NormalizeBudgetsResponse {
    updated_count: usize,
    months_evaluated: i32,
    window_start_month: Option<String>,
    window_end_month: Option<String>,
    categories: Vec<Category>,
}

fn current_local_month() -> String {
    crate::date_util::current_ym()
}

fn compute_median(vals: &[i64]) -> i64 {
    if vals.is_empty() {
        return 0;
    }
    let mut sorted = vals.to_vec();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        ((sorted[mid - 1] + sorted[mid]) as f64 / 2.0).round() as i64
    } else {
        sorted[mid]
    }
}

fn apply_buffer_and_round(base_cents: i64, buffer_pct: f64, round_to_cents: i64) -> Option<i64> {
    if base_cents <= 0 {
        return None;
    }
    let buffered = (base_cents as f64 * (1.0 + buffer_pct / 100.0)).round() as i64;
    if buffered <= 0 {
        return None;
    }
    if round_to_cents <= 0 {
        return Some(buffered);
    }
    let rounded = ((buffered as f64 / round_to_cents as f64).round() as i64) * round_to_cents;
    // Never round a positive spend down to $0
    Some(rounded.max(round_to_cents))
}

pub async fn compute_budget_suggestions_as_of(
    pool: &SqlitePool,
    current_month: &str,
    months_requested: i32,
    method: NormalizeMethod,
    round_to_cents: i64,
    buffer_pct: f64,
) -> AppResult<BudgetSuggestionsResponse> {
    let months_requested = if months_requested <= 0 {
        0
    } else {
        months_requested.clamp(1, 60)
    };
    let round_to_cents = round_to_cents.clamp(0, 100_000);
    let buffer_pct = buffer_pct.clamp(-50.0, 100.0);

    // 1. Find completed previous months that have real non-transfer ledger activity.
    //    Exclude the incomplete current month (and any future-dated anomalies).
    //    Fall back to including current_month only if the ledger has 0 prior completed months.
    let mut active_months: Vec<String> = sqlx::query_as::<_, (String,)>(
        r#"
        SELECT DISTINCT substr(tx_date, 1, 7) AS ym
        FROM transactions
        WHERE is_transfer = 0
          AND is_excluded = 0
          AND substr(tx_date, 1, 7) < ?1
        ORDER BY ym ASC
        "#,
    )
    .bind(current_month)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| r.0)
    .collect();

    if active_months.is_empty() {
        active_months = sqlx::query_as::<_, (String,)>(
            r#"
            SELECT DISTINCT substr(tx_date, 1, 7) AS ym
            FROM transactions
            WHERE is_transfer = 0
              AND is_excluded = 0
              AND substr(tx_date, 1, 7) <= ?1
            ORDER BY ym ASC
            "#,
        )
        .bind(current_month)
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| r.0)
        .collect();
    }

    let window_months: Vec<String> = if months_requested > 0 && active_months.len() > months_requested as usize {
        active_months[active_months.len() - months_requested as usize..].to_vec()
    } else {
        active_months
    };

    let months_evaluated = window_months.len() as i32;
    let window_start_month = window_months.first().cloned();
    let window_end_month = window_months.last().cloned();

    let expense_cats = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories WHERE kind = 'expense' ORDER BY sort_order ASC, name ASC",
    )
    .fetch_all(pool)
    .await?;

    // 2. Load per-(category_id, month) net spending (outflows minus refunds) inside the
    //    evaluated window, using the same rule as the Overview.
    let mut spend_by_cat_month: HashMap<(String, String), i64> = HashMap::new();
    if let (Some(start_ym), Some(end_ym)) = (&window_start_month, &window_end_month) {
        let rows: Vec<(String, String, i64)> = sqlx::query_as(&format!(
            r#"
            SELECT t.category_id, substr(t.tx_date, 1, 7) AS ym, COALESCE(SUM({SPENDING_CENTS}), 0)
            FROM transactions t
            {CATEGORY_JOIN}
            WHERE t.category_id IS NOT NULL
              AND {IS_SPENDING}
              AND t.is_transfer = 0
              AND t.is_excluded = 0
              AND substr(t.tx_date, 1, 7) >= ?1
              AND substr(t.tx_date, 1, 7) <= ?2
            GROUP BY t.category_id, ym
            "#
        ))
        .bind(start_ym)
        .bind(end_ym)
        .fetch_all(pool)
        .await?;

        for (cid, ym, amt) in rows {
            spend_by_cat_month.insert((cid, ym), amt.max(0));
        }
    }

    let mut suggestions = Vec::with_capacity(expense_cats.len());
    for cat in expense_cats {
        let series: Vec<i64> = window_months
            .iter()
            .map(|ym| {
                spend_by_cat_month
                    .get(&(cat.id.clone(), ym.clone()))
                    .copied()
                    .unwrap_or(0)
            })
            .collect();

        let total_spent: i64 = series.iter().sum();
        let months_with_spend = series.iter().filter(|&&v| v > 0).count() as i32;
        let avg_monthly = if months_evaluated > 0 {
            (total_spent as f64 / months_evaluated as f64).round() as i64
        } else {
            0
        };
        let median_monthly = compute_median(&series);
        let min_monthly = series.iter().copied().min().unwrap_or(0);
        let max_monthly = series.iter().copied().max().unwrap_or(0);
        let latest_month = series.last().copied().unwrap_or(0);

        let base = match method {
            NormalizeMethod::Average => avg_monthly,
            NormalizeMethod::Median => median_monthly,
        };
        let suggested = apply_buffer_and_round(base, buffer_pct, round_to_cents);

        suggestions.push(CategoryBudgetSuggestion {
            category_id: cat.id,
            category_name: cat.name,
            current_budget_cents: cat.monthly_budget_cents,
            suggested_budget_cents: suggested,
            avg_monthly_cents: avg_monthly,
            median_monthly_cents: median_monthly,
            min_monthly_cents: min_monthly,
            max_monthly_cents: max_monthly,
            latest_month_cents: latest_month,
            total_spent_cents: total_spent,
            months_evaluated,
            months_with_spend,
        });
    }

    Ok(BudgetSuggestionsResponse {
        months_requested,
        months_evaluated,
        method: method.as_str().to_string(),
        round_to_cents,
        buffer_pct,
        window_start_month,
        window_end_month,
        suggestions,
    })
}

async fn get_budget_suggestions(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Query(q): Query<BudgetSuggestionsQuery>,
) -> AppResult<Json<BudgetSuggestionsResponse>> {
    let method = NormalizeMethod::parse(q.method.as_deref())?;
    let months = q.months.unwrap_or(6);
    let round_to = q.round_to_cents.unwrap_or(500); // default nearest $5
    let buffer = q.buffer_pct.unwrap_or(0.0);
    let cur = current_local_month();
    let res =
        compute_budget_suggestions_as_of(&state.pool, &cur, months, method, round_to, buffer)
            .await?;
    Ok(Json(res))
}

async fn normalize_budgets(
    State(state): State<AppState>,
    AuthUser(_): AuthUser,
    Json(req): Json<NormalizeBudgetsRequest>,
) -> AppResult<Json<NormalizeBudgetsResponse>> {
    let method = NormalizeMethod::parse(req.method.as_deref())?;
    let months = req.months.unwrap_or(6);
    let round_to = req.round_to_cents.unwrap_or(500);
    let buffer = req.buffer_pct.unwrap_or(0.0);
    let cur = current_local_month();

    let preview =
        compute_budget_suggestions_as_of(&state.pool, &cur, months, method, round_to, buffer)
            .await?;

    let target_filter: Option<std::collections::HashSet<String>> = req
        .category_ids
        .filter(|ids| !ids.is_empty())
        .map(|ids| ids.into_iter().collect());

    let mut tx = state.pool.begin().await?;
    let mut updated_count = 0usize;

    for s in &preview.suggestions {
        // Skip Uncategorized during bulk normalization unless explicitly requested
        if target_filter.is_none() && s.category_name.eq_ignore_ascii_case("Uncategorized") {
            continue;
        }
        if let Some(ref set) = target_filter
            && !set.contains(&s.category_id)
        {
            continue;
        }
        if let Some(next_budget) = s.suggested_budget_cents {
            sqlx::query("UPDATE categories SET monthly_budget_cents = ?1 WHERE id = ?2")
                .bind(next_budget)
                .bind(&s.category_id)
                .execute(&mut *tx)
                .await?;
            updated_count += 1;
        }
    }

    tx.commit().await?;

    let categories = sqlx::query_as::<_, Category>(
        "SELECT * FROM categories ORDER BY sort_order ASC, name ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(NormalizeBudgetsResponse {
        updated_count,
        months_evaluated: preview.months_evaluated,
        window_start_month: preview.window_start_month,
        window_end_month: preview.window_end_month,
        categories,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_and_rounding_behave_cleanly() {
        assert_eq!(compute_median(&[10_000, 12_000, 100_000]), 12_000);
        assert_eq!(compute_median(&[10_000, 12_000, 14_000, 100_000]), 13_000);
        assert_eq!(apply_buffer_and_round(0, 10.0, 500), None);
        assert_eq!(apply_buffer_and_round(113_188, 0.0, 500), Some(113_000));
        assert_eq!(apply_buffer_and_round(113_188, 0.0, 1000), Some(113_000));
        assert_eq!(apply_buffer_and_round(113_188, 5.0, 500), Some(119_000));
        assert_eq!(apply_buffer_and_round(113_188, 0.0, 0), Some(113_188));
        // Positive tiny spend rounds up to step instead of $0
        assert_eq!(apply_buffer_and_round(800, 0.0, 2500), Some(2500));
    }
}
