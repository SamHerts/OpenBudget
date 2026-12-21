mod bills;
pub mod cashflow;
mod net_worth;
mod overview;
pub mod saved;
mod timeframes;

pub use bills::{
    compute_bills_for_month, compute_bills_for_month_as_of, occurrence_due_date_for_month,
};
pub use net_worth::{compute_current_net_worth, compute_net_worth_history};
pub use overview::{compute_dashboard_overview, compute_monthly_overview};

use serde::Serialize;

use crate::db::models::RecurringBill;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverviewTimeframe {
    Month,
    ThreeMonths,
    SixMonths,
    Ytd,
    TwelveMonths,
    AllTime,
    Custom,
}

impl OverviewTimeframe {
    pub fn parse(raw: Option<&str>) -> AppResult<Self> {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("month") | Some("1m") => Ok(Self::Month),
            Some("3m") => Ok(Self::ThreeMonths),
            Some("6m") => Ok(Self::SixMonths),
            Some("ytd") => Ok(Self::Ytd),
            Some("12m") | Some("1y") => Ok(Self::TwelveMonths),
            Some("all") | Some("all_time") => Ok(Self::AllTime),
            Some("custom") => Ok(Self::Custom),
            Some(other) => Err(AppError::BadRequest(format!(
                "Unsupported timeframe '{other}'. Expected one of: month, 3m, 6m, ytd, 12m, all, custom"
            ))),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::ThreeMonths => "3m",
            Self::SixMonths => "6m",
            Self::Ytd => "ytd",
            Self::TwelveMonths => "12m",
            Self::AllTime => "all",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OverviewRequest {
    pub timeframe: OverviewTimeframe,
    pub anchor_month: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

impl OverviewRequest {
    pub fn month(month: &str) -> Self {
        Self {
            timeframe: OverviewTimeframe::Month,
            anchor_month: month.to_string(),
            start_date: None,
            end_date: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CategorySpendItem {
    pub category_id: Option<String>,
    pub category_name: String,
    pub color: String,
    pub spent_cents: i64,
    pub budget_cents: Option<i64>,
    pub monthly_budget_cents: Option<i64>,
    /// Rollover carried into a single-month view (already included in `budget_cents`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rollover_cents: Option<i64>,
    pub avg_monthly_spent_cents: i64,
    pub percent_of_spending: f64,
    pub transaction_count: i64,
}

#[derive(Debug, Serialize)]
pub struct MerchantSpendItem {
    pub merchant: String,
    pub spent_cents: i64,
    pub transaction_count: i64,
}

#[derive(Debug, Serialize)]
pub struct MonthlyTrendPoint {
    pub month: String, // YYYY-MM
    pub income_cents: i64,
    pub spending_cents: i64,
    pub net_cents: i64,
    pub savings_rate_pct: f64,
    /// Saved/Invested in the month (contributions, savings category, mortgage principal,
    /// less withdrawals).
    pub saved_invested_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct NetWorthPoint {
    pub month: String,
    pub cash_cents: i64,
    pub investments_cents: i64,
    pub retirement_cents: i64,
    pub other_assets_cents: i64,
    pub total_assets_cents: i64,
    pub liabilities_cents: i64,
    pub net_worth_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct BillStatusItem {
    pub bill: RecurringBill,
    pub category_name: Option<String>,
    pub account_name: Option<String>,
    /// Due date of the (earliest unpaid, else last) occurrence in the viewed month,
    /// or the next due date when the bill is not due this month.
    pub due_date: String,
    /// paid | upcoming | overdue | awaiting (due date passed but statements not imported yet) | not_due
    pub status: String,
    /// Human-readable explanation of the status (e.g. "Paid Nov 30 · 1 day early").
    pub status_detail: String,
    /// Whether the bill has at least one occurrence in the viewed month.
    pub is_due_in_period: bool,
    /// Whether the bill's active billing cycle covering the viewed month has been paid
    /// (true for `paid`, and true for `not_due` bills whose current quarterly/semiannual/annual cycle was paid).
    pub cycle_paid: bool,
    /// Number of occurrences in the viewed month (weekly/biweekly can be > 1).
    pub occurrences_in_period: i64,
    pub paid_occurrences: i64,
    /// All due dates in the viewed month.
    pub due_dates: Vec<String>,
    /// Next due date strictly after the viewed month's occurrences.
    pub next_due_date: Option<String>,
    /// Days from today until `due_date` (negative = past).
    pub days_until_due: i64,
    pub actual_amount_cents: i64,
    pub paid_amount_cents: i64,
    pub offset_amount_cents: i64,
    pub offset_matched: bool,
    pub net_amount_cents: i64,
    /// Normalized monthly cost (annual / 12, semiannual / 6, quarterly / 3, weekly * 52 / 12 ...), net of offsets.
    pub monthly_equivalent_cents: i64,
    pub paid_date: Option<String>,
    pub last_paid_date: Option<String>,
    pub avg_6m_cents: Option<i64>,
    pub drift_pct: Option<f64>,
    pub is_anomaly: bool,
    pub payment_id: Option<String>,
    /// Non-null when a manual (non-document) payment record paid this month (eligible for Undo).
    pub manual_payment_id: Option<String>,
    /// Latest imported transaction date covering this bill's account (data freshness).
    pub data_through: Option<String>,
    /// Typical day-of-month this bill actually posts, from recent matched charges.
    pub typical_day: Option<i64>,
    /// True when `typical_day` differs from the configured due day by more than 3 days.
    pub due_day_mismatch: bool,
    /// Schedule anchor actually used (configured or inferred) for non-monthly bills.
    pub effective_anchor_date: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct NetWorthSummary {
    pub net_worth_cents: i64,
    pub total_assets_cents: i64,
    pub total_liabilities_cents: i64,
    pub cash_cents: i64,
    pub investments_cents: i64,
    pub retirement_cents: i64,
    pub other_assets_cents: i64,
    pub monthly_change_cents: i64,
    pub period_change_cents: Option<i64>,
    pub period_change_pct: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct TimeframeSummaryItem {
    pub key: String,
    pub label: String,
    pub date_range_label: String,
    pub start_date: String,
    pub end_date: String,
    pub month_count: i32,
    pub active_month_count: i32,
    pub income_cents: i64,
    pub spending_cents: i64,
    pub net_savings_cents: i64,
    pub savings_rate_pct: f64,
    pub avg_monthly_income_cents: i64,
    pub avg_monthly_spending_cents: i64,
    pub avg_monthly_savings_cents: i64,
    pub transaction_count: i64,
    pub net_worth_change_cents: Option<i64>,
    pub net_worth_change_pct: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct MonthlyDashboardOverview {
    pub month: String,
    pub timeframe: String,
    pub timeframe_label: String,
    pub date_range_label: String,
    pub start_date: String,
    pub end_date: String,
    pub month_count: i32,
    pub active_month_count: i32,
    pub day_count: i64,
    pub transaction_count: i64,
    pub income_cents: i64,
    pub spending_cents: i64,
    pub net_savings_cents: i64,
    pub savings_rate_pct: f64,
    pub avg_monthly_income_cents: i64,
    pub avg_monthly_spending_cents: i64,
    pub avg_monthly_savings_cents: i64,
    pub prev_month_spending_cents: i64,
    pub spending_delta_pct: Option<f64>,
    pub prev_income_cents: i64,
    pub income_delta_pct: Option<f64>,
    pub comparison_label: Option<String>,
    pub bills_month: String,
    pub pending_inbox_count: i64,
    pub net_worth: NetWorthSummary,
    pub spending_by_category: Vec<CategorySpendItem>,
    pub top_merchants: Vec<MerchantSpendItem>,
    pub monthly_trends: Vec<MonthlyTrendPoint>,
    pub net_worth_trend: Vec<NetWorthPoint>,
    pub timeframe_summaries: Vec<TimeframeSummaryItem>,
    pub bills: Vec<BillStatusItem>,
    pub saved_invested: saved::SavedInvestedSummary,
}


pub fn default_current_month() -> String {
    crate::date_util::current_ym()
}
