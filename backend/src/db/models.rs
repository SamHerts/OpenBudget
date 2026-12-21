use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct User {
    pub id: String,
    pub username: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub display_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ApiTokenRow {
    pub id: String,
    pub user_id: String,
    pub name: String,
    #[serde(skip_serializing)]
    pub token_hash: String,
    pub token_prefix: String,
    pub scopes: String,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub institution: String,
    pub account_type: String,
    pub account_class: String,
    pub last_four: Option<String>,
    pub currency: String,
    pub current_balance_cents: i64,
    pub balance_updated_at: Option<String>,
    pub include_in_net_worth: i64,
    pub is_archived: i64,
    pub notes: String,
    pub provider_type: String,
    pub external_account_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Whether this account's own income and spending count toward household cash flow.
    pub include_in_cash_flow: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BalanceSnapshot {
    pub id: String,
    pub account_id: String,
    pub snapshot_date: String,
    pub balance_cents: i64,
    pub source: String,
    pub document_id: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub color: String,
    pub icon: String,
    pub monthly_budget_cents: Option<i64>,
    pub rollover_enabled: i64,
    pub rollover_start_month: Option<String>,
    pub rollover_carry_negative: i64,
    pub rollover_cap_cents: Option<i64>,
    pub sort_order: i64,
    pub is_system: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BudgetOverride {
    pub category_id: String,
    pub month: String,
    pub budget_cents: i64,
    pub notes: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ParserProfile {
    pub id: String,
    pub name: String,
    pub format: String,
    pub institution: String,
    pub default_account_id: Option<String>,
    pub config_json: String,
    pub is_builtin: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DocumentRecord {
    pub id: String,
    pub original_filename: String,
    pub stored_path: String,
    pub mime_type: String,
    pub file_size_bytes: i64,
    pub sha256: String,
    pub source: String,
    pub document_kind: String,
    pub parser_used: String,
    pub account_id: Option<String>,
    pub status: String,
    pub extracted_text: Option<String>,
    pub staged_payload_json: Option<String>,
    pub warnings_json: String,
    pub error_message: Option<String>,
    pub statement_date: Option<String>,
    pub committed_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TransactionExpanded {
    pub id: String,
    pub account_id: String,
    pub account_name: String,
    pub account_type: String,
    pub tx_date: String,
    pub post_date: Option<String>,
    pub merchant: String,
    pub raw_description: String,
    pub amount_cents: i64,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub is_transfer: i64,
    /// Set when this row is a leg of a linked transfer.
    pub transfer_id: Option<String>,
    pub transfer_kind: Option<String>,
    /// The account on the other side of the transfer.
    pub transfer_counterparty_account_id: Option<String>,
    pub transfer_counterparty_account_name: Option<String>,
    /// The other leg's transaction, when that account has one.
    pub transfer_counterpart_tx_id: Option<String>,
    /// Set when this row is a mortgage payment matched to its statement: the principal
    /// part counts as Saved/Invested, interest and escrow as spending.
    pub mortgage_principal_cents: Option<i64>,
    pub mortgage_interest_cents: Option<i64>,
    pub mortgage_escrow_cents: Option<i64>,
    pub is_pending: i64,
    pub is_excluded: i64,
    pub notes: String,
    pub tags_json: String,
    pub document_id: Option<String>,
    pub document_filename: Option<String>,
    pub bill_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct CategorizationRule {
    pub id: String,
    pub name: String,
    pub priority: i64,
    pub match_field: String,
    pub match_type: String,
    pub match_pattern: String,
    pub account_id: Option<String>,
    pub min_amount_cents: Option<i64>,
    pub max_amount_cents: Option<i64>,
    pub set_category_id: Option<String>,
    pub set_merchant: Option<String>,
    pub set_is_transfer: Option<i64>,
    pub set_tags_json: Option<String>,
    pub is_active: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Paystub {
    pub id: String,
    pub pay_date: String,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub employer: String,
    pub gross_pay_cents: i64,
    pub net_pay_cents: i64,
    pub federal_tax_cents: i64,
    pub state_tax_cents: i64,
    pub fica_tax_cents: i64,
    pub medicare_tax_cents: i64,
    pub retirement_401k_cents: i64,
    pub hsa_cents: i64,
    pub health_insurance_cents: i64,
    pub other_pretax_cents: i64,
    pub post_tax_deductions_cents: i64,
    pub employer_match_cents: i64,
    pub line_items_json: String,
    pub deposit_account_id: Option<String>,
    pub retirement_account_id: Option<String>,
    pub hsa_account_id: Option<String>,
    pub document_id: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct RecurringBill {
    pub id: String,
    pub name: String,
    pub vendor_pattern: String,
    #[sqlx(default)]
    pub vendor_match_type: String,
    pub category_id: Option<String>,
    pub account_id: Option<String>,
    pub expected_amount_cents: i64,
    pub offset_cents: i64,
    pub offset_pattern: String,
    pub offset_label: String,
    pub frequency: String,
    pub due_day: i64,
    pub autopay: i64,
    pub is_active: i64,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
    #[sqlx(default)]
    pub anchor_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BillPayment {
    pub id: String,
    pub bill_id: String,
    pub billing_month: String,
    pub due_date: String,
    pub paid_date: Option<String>,
    pub amount_cents: i64,
    pub status: String,
    pub transaction_id: Option<String>,
    pub document_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MortgageStatement {
    pub id: String,
    pub account_id: Option<String>,
    pub statement_date: String,
    pub due_date: Option<String>,
    pub servicer: String,
    pub loan_number_last_four: Option<String>,
    pub unpaid_principal_cents: i64,
    pub escrow_balance_cents: i64,
    pub interest_rate_millipct: i64,
    pub payment_due_cents: i64,
    pub principal_due_cents: i64,
    pub interest_due_cents: i64,
    pub escrow_due_cents: i64,
    pub ytd_principal_cents: i64,
    pub ytd_interest_cents: i64,
    pub ytd_escrow_cents: i64,
    pub document_id: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct W2Form {
    pub id: String,
    pub tax_year: i64,
    pub employer: String,
    pub employee_name: String,
    pub box1_wages_cents: i64,
    pub box2_fed_tax_cents: i64,
    pub box3_ss_wages_cents: i64,
    pub box4_ss_tax_cents: i64,
    pub box5_medicare_wages_cents: i64,
    pub box6_medicare_tax_cents: i64,
    pub box12_401k_trad_cents: i64,
    pub box12_401k_roth_cents: i64,
    pub box12_hsa_cents: i64,
    pub box12_health_cents: i64,
    pub box16_state_wages_cents: i64,
    pub box17_state_tax_cents: i64,
    pub state_code: String,
    pub document_id: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TaxReturn {
    pub id: String,
    pub tax_year: i64,
    pub filing_status: String,
    pub total_income_cents: i64,
    pub agi_cents: i64,
    pub deduction_type: String,
    pub deduction_cents: i64,
    pub taxable_income_cents: i64,
    pub total_tax_cents: i64,
    pub total_payments_cents: i64,
    pub refund_cents: i64,
    pub amount_owed_cents: i64,
    pub state_tax_cents: i64,
    pub document_id: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct InvestmentStatement {
    pub id: String,
    pub account_id: String,
    pub statement_date: String,
    pub period_start: Option<String>,
    pub beginning_balance_cents: i64,
    pub ending_balance_cents: i64,
    pub cash_balance_cents: i64,
    pub securities_value_cents: i64,
    pub employee_contributions_cents: i64,
    pub employer_contributions_cents: i64,
    pub ytd_employee_contributions_cents: i64,
    pub ytd_employer_contributions_cents: i64,
    pub dividends_cents: i64,
    pub ytd_dividends_cents: i64,
    pub fees_cents: i64,
    pub net_transfers_cents: i64,
    pub gain_loss_cents: i64,
    pub ytd_gain_loss_cents: i64,
    pub vested_balance_cents: Option<i64>,
    pub prior_year_end_value_cents: Option<i64>,
    pub estimated_annual_income_cents: i64,
    pub document_id: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct InvestmentHolding {
    pub id: String,
    pub account_id: String,
    pub statement_id: Option<String>,
    pub as_of_date: String,
    pub symbol: String,
    pub name: String,
    pub asset_class: String,
    pub quantity: f64,
    pub price_cents: i64,
    pub market_value_cents: i64,
    pub cost_basis_cents: Option<i64>,
    pub unrealized_gain_cents: Option<i64>,
    pub prior_market_value_cents: Option<i64>,
    pub est_annual_income_cents: Option<i64>,
    pub yield_bps: Option<i64>,
    pub weight_bps: Option<i64>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct InvestmentProjectionSettings {
    pub id: String,
    pub current_age: i64,
    pub retirement_age: i64,
    pub annual_salary_cents: i64,
    pub salary_growth_bps: i64,
    pub expected_return_bps: i64,
    pub inflation_bps: i64,
    pub safe_withdrawal_bps: i64,
    pub employee_401k_mode: String,
    pub employee_401k_bps: i64,
    pub employee_401k_monthly_cents: i64,
    pub employer_match_mode: String,
    pub employer_match_rate_bps: i64,
    pub employer_match_cap_bps: i64,
    pub employer_base_bps: i64,
    pub employer_match_monthly_cents: i64,
    pub ira_monthly_cents: i64,
    pub brokerage_monthly_cents: i64,
    pub hsa_monthly_cents: i64,
    pub extra_monthly_cents: i64,
    pub annual_lump_sum_cents: i64,
    pub enforce_irs_401k_cap: i64,
    pub included_account_ids_json: String,
    pub updated_at: String,
}

/// Investment, retirement and HSA accounts stay out of household cash flow by default.
pub fn default_include_in_cash_flow(account_type: &str) -> bool {
    !matches!(account_type, "investment" | "retirement" | "hsa")
}

pub fn default_account_class(account_type: &str) -> &'static str {
    match account_type {
        "credit_card" | "loan" | "mortgage" => "liability",
        _ => "asset",
    }
}
