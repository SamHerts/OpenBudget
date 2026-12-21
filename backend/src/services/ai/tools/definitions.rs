use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::services::ai::provider::LlmToolDefinition;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiNavigationAction {
    Dashboard {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        timeframe: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        month: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ytd_year: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        custom_start: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        custom_end: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        chart_mode: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight: Option<String>,
    },
    Transactions {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        search: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        merchant: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        category_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        month: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from_date: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_date: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        direction: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        include_transfers: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        include_excluded: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        min_amount_cents: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max_amount_cents: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sort_by: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        chart_mode: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight_tx_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        context_title: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        context_subtitle: Option<String>,
    },
    Networth {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        months: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        section: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight_account_id: Option<String>,
    },
    Mortgage {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        section: Option<String>,
    },
    Investments {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        section: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },
    Documents {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        document_kind: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        status: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        search: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        document_id: Option<String>,
    },
    Bills {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        month: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        filter: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        show_chart: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight_bill_id: Option<String>,
    },
    Paystubs {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        year: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        chart_mode: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        section: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight_paystub_id: Option<String>,
    },
    Taxes {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        year: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        section: Option<String>,
    },
    Budgets {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        month: Option<String>,
    },
    /// Settings tabs for categories, categorization rules and parser profiles.
    Rules {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        tab: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight_id: Option<String>,
    },
    Inbox {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        status: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        document_id: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct ToolExecutionOutcome {
    pub result: Value,
    pub navigation: Option<(UiNavigationAction, bool)>,
}

pub fn tool_definitions() -> Vec<LlmToolDefinition> {
    vec![
        LlmToolDefinition {
            name: "get_overview".into(),
            description: "Get multi-timeframe financial overview KPIs (income, spending, net savings, savings rate, category spending vs budgets, top merchants, monthly cashflow trends, net worth summary, and timeframe comparison table).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "timeframe": {
                        "type": "string",
                        "enum": ["month", "3m", "6m", "ytd", "12m", "all", "custom"],
                        "description": "Timeframe horizon. Defaults to 'month'."
                    },
                    "month": {
                        "type": "string",
                        "description": "Anchor month in YYYY-MM format (used for month/ytd/trailing windows)."
                    },
                    "start_date": {
                        "type": "string",
                        "description": "Start date YYYY-MM-DD when timeframe is 'custom'."
                    },
                    "end_date": {
                        "type": "string",
                        "description": "End date YYYY-MM-DD when timeframe is 'custom'."
                    }
                }
            }),
        },
        LlmToolDefinition {
            name: "query_transactions".into(),
            description: "Query exact filtered transaction totals (count, inflow, outflow) and sanitized top matching transactions. Use for specific purchases, merchant searches, category drills, large expenses, or account activity.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "search": { "type": "string", "description": "Substring search across merchant or sanitized notes." },
                    "merchant": { "type": "string", "description": "Exact or partial merchant name filter." },
                    "category": { "type": "string", "description": "Category name (e.g. 'Groceries') or 'Uncategorized'." },
                    "account": { "type": "string", "description": "Account name (e.g. 'Chase Sapphire')." },
                    "month": { "type": "string", "description": "Single month YYYY-MM." },
                    "from_date": { "type": "string", "description": "Start date YYYY-MM-DD." },
                    "to_date": { "type": "string", "description": "End date YYYY-MM-DD." },
                    "direction": { "type": "string", "enum": ["all", "expense", "income"] },
                    "min_amount_dollars": { "type": "number", "description": "Minimum absolute dollar amount." },
                    "max_amount_dollars": { "type": "number", "description": "Maximum absolute dollar amount." },
                    "include_transfers": { "type": "boolean", "description": "Include internal transfers/CC payments (default false for spending analysis)." },
                    "sort_by": { "type": "string", "enum": ["date_desc", "date_asc", "amount_desc", "amount_asc"] },
                    "limit": { "type": "integer", "description": "Max rows to return (1-40, default 20)." }
                }
            }),
        },
        LlmToolDefinition {
            name: "aggregate_transactions".into(),
            description: "Run an exact SQL GROUP BY aggregation over transactions (by month, year, category, merchant, or account) for trends, period comparisons, and rankings.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "group_by": {
                        "type": "string",
                        "enum": ["month", "year", "category", "merchant", "account"],
                        "description": "Dimension to group by."
                    },
                    "search": { "type": "string" },
                    "merchant": { "type": "string" },
                    "category": { "type": "string" },
                    "account": { "type": "string" },
                    "from_date": { "type": "string", "description": "YYYY-MM-DD" },
                    "to_date": { "type": "string", "description": "YYYY-MM-DD" },
                    "direction": { "type": "string", "enum": ["all", "expense", "income"] },
                    "include_transfers": { "type": "boolean", "description": "Default false." },
                    "limit": { "type": "integer", "description": "Max groups (default 24)." }
                },
                "required": ["group_by"]
            }),
        },
        LlmToolDefinition {
            name: "get_net_worth".into(),
            description: "Get current net worth breakdown (assets, liabilities, cash, brokerage, retirement/HSA), all active sanitized accounts with current balances, and monthly historical net worth trajectory.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "months": {
                        "type": "integer",
                        "description": "Number of historical months (e.g. 6, 12, 24) or 0 for all available history."
                    }
                }
            }),
        },
        LlmToolDefinition {
            name: "get_bills".into(),
            description: "Get recurring bills & subscriptions (weekly/biweekly/monthly/quarterly/semiannual/annual) for a month, including paid/upcoming/overdue/awaiting/not_due status, cycle_paid flag, real due dates, next due date for off-cycle bills, credit card reimbursement offsets, net amounts, monthly-equivalent cost, 6-month averages, and >=15% drift anomalies.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "month": { "type": "string", "description": "YYYY-MM (defaults to current month)." },
                    "status_filter": { "type": "string", "enum": ["all", "paid", "upcoming", "overdue", "awaiting", "not_due", "anomalies"] }
                }
            }),
        },
        LlmToolDefinition {
            name: "get_mortgages".into(),
            description: "Get mortgage statements including unpaid principal, interest rate (APR), escrow balance, monthly principal/interest/escrow split, and YTD equity/interest totals.".into(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        LlmToolDefinition {
            name: "get_investments".into(),
            description: "Get investments and retirement portfolio overview: brokerage/retirement/HSA balances, past performance, YTD contributions & employer match, vested balance, itemized & aggregated holdings, asset class allocation, tax bucket allocation, and saved retirement projection parameters.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Optional account name to filter to." }
                }
            }),
        },
        LlmToolDefinition {
            name: "get_paystubs".into(),
            description: "Get sanitized paystub compensation summaries (gross pay, net take-home, federal/state/FICA/Medicare taxes, 401k, HSA, health insurance, employer match, effective tax rate) for a specific year or across all years.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "year": { "type": "integer", "description": "Optional 4-digit tax year (e.g. 2026). Omit to summarize all years." }
                }
            }),
        },
        LlmToolDefinition {
            name: "get_taxes".into(),
            description: "Get sanitized W-2 summaries, Form 1040 tax return metrics (AGI, deductions, taxable income, total tax, effective tax rate, refund/owed), and yearly IRS 401(k)/HSA contribution limit reconciliation.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "year": { "type": "integer", "description": "Optional 4-digit tax year to filter to." }
                }
            }),
        },
        LlmToolDefinition {
            name: "get_rules_and_budgets".into(),
            description: "Get configured categories with monthly budget targets, active categorization rules summary, uncategorized transaction count, and staged inbox document counts.".into(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        LlmToolDefinition {
            name: "navigate_ui".into(),
            description: "Navigate HomeBudget's UI to the exact native page, filters, chart, or spotlighted section that visually proves your answer. Always use native app charts via this tool instead of drawing ASCII charts. Set primary=true for the main view to auto-open immediately; optional primary=false adds extra clickable view chips.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "kind": {
                        "type": "string",
                        "enum": ["dashboard", "transactions", "networth", "investments", "mortgage", "bills", "paystubs", "taxes", "documents", "budgets", "rules", "inbox"],
                        "description": "Target app page."
                    },
                    "label": {
                        "type": "string",
                        "description": "Short button label describing the destination (e.g. 'Groceries Monthly Chart (6M)')."
                    },
                    "primary": {
                        "type": "boolean",
                        "description": "True to auto-navigate immediately; false for a secondary clickable chip (default true for first navigation)."
                    },
                    "timeframe": {
                        "type": "string",
                        "enum": ["month", "3m", "6m", "ytd", "12m", "all", "custom"],
                        "description": "For kind='dashboard'."
                    },
                    "month": { "type": "string", "description": "YYYY-MM for dashboard, transactions, bills, or budgets." },
                    "ytd_year": { "type": "integer", "description": "For kind='dashboard' when timeframe='ytd'." },
                    "custom_start": { "type": "string", "description": "YYYY-MM-DD for dashboard custom range." },
                    "custom_end": { "type": "string", "description": "YYYY-MM-DD for dashboard custom range." },
                    "chart_mode": {
                        "type": "string",
                        "description": "Native chart selector: 'cashflow'|'networth' (dashboard), 'none'|'monthly'|'category'|'merchant' (transactions), 'breakdown'|'trend' (paystubs)."
                    },
                    "highlight": {
                        "type": "string",
                        "enum": ["kpis", "chart", "categories", "budgets", "merchants", "bills", "timeframes"],
                        "description": "Section to spotlight on dashboard."
                    },
                    "search": { "type": "string", "description": "For kind='transactions'." },
                    "merchant": { "type": "string", "description": "For kind='transactions'." },
                    "category": { "type": "string", "description": "Category name (or 'Uncategorized') for kind='transactions'; resolved to ID automatically." },
                    "account": { "type": "string", "description": "Account name for kind='transactions', kind='networth', or kind='investments'; resolved to ID automatically." },
                    "from_date": { "type": "string", "description": "YYYY-MM-DD for kind='transactions'." },
                    "to_date": { "type": "string", "description": "YYYY-MM-DD for kind='transactions'." },
                    "direction": { "type": "string", "enum": ["all", "expense", "income"], "description": "For kind='transactions'." },
                    "include_transfers": { "type": "boolean", "description": "For kind='transactions'." },
                    "min_amount_dollars": { "type": "number", "description": "For kind='transactions'." },
                    "max_amount_dollars": { "type": "number", "description": "For kind='transactions'." },
                    "sort_by": { "type": "string", "enum": ["date_desc", "date_asc", "amount_desc", "amount_asc"], "description": "For kind='transactions'." },
                    "context_title": { "type": "string", "description": "Banner title shown on Transactions page." },
                    "context_subtitle": { "type": "string", "description": "Banner subtitle shown on Transactions page." },
                    "months": { "type": "integer", "description": "For kind='networth': 6, 12, 24, or 0 for all history." },
                    "section": { "type": "string", "description": "Section to spotlight on networth ('kpis'|'chart'|'accounts'), investments ('kpis'|'accounts'|'performance'|'holdings'|'allocation'|'projections'|'statements'), mortgage ('kpis'|'equity'|'chart'|'calculator'|'history'), paystubs ('kpis'|'chart'|'history'), or taxes ('kpis'|'chart'|'reconciliation'|'returns'|'w2s')." },
                    "document_kind": { "type": "string", "enum": ["statement", "paystub", "bill", "balance_statement", "mortgage", "w2", "tax_return", "unknown"], "description": "For kind='documents': filter archived source documents by type." },
                    "filter": { "type": "string", "enum": ["all", "due", "paid", "upcoming", "overdue", "awaiting", "not_due", "anomalies"], "description": "For kind='bills'." },
                    "show_chart": { "type": "boolean", "description": "For kind='bills': show native recurring bills breakdown chart." },
                    "bill_name": { "type": "string", "description": "Bill name to spotlight on kind='bills'." },
                    "year": { "type": "integer", "description": "Target year for kind='paystubs' or kind='taxes'." },
                    "tab": { "type": "string", "enum": ["rules", "categories", "parsers"], "description": "For kind='rules' (Settings): categorization rules, categories, or parser profiles. Monthly budgets are kind='budgets'." },
                    "status": { "type": "string", "enum": ["staged", "committed", "error", "discarded"], "description": "For kind='inbox' or kind='documents'." },
                    "document_id": { "type": "string", "description": "Specific document ID to open in kind='documents' or kind='inbox'." }
                },
                "required": ["kind", "label"]
            }),
        },
    ]
}

pub fn tool_progress_label(tool_name: &str, args: &Value) -> String {
    match tool_name {
        "get_overview" => {
            let tf = args["timeframe"].as_str().unwrap_or("month");
            format!("Loading {tf} financial overview...")
        }
        "query_transactions" => {
            if let Some(c) = args["category"].as_str() {
                format!("Querying {c} transactions...")
            } else if let Some(m) = args["merchant"].as_str().or_else(|| args["search"].as_str()) {
                format!("Searching transactions for \"{m}\"...")
            } else {
                "Querying filtered transactions...".into()
            }
        }
        "aggregate_transactions" => {
            let gb = args["group_by"].as_str().unwrap_or("month");
            format!("Aggregating ledger totals by {gb}...")
        }
        "get_net_worth" => "Computing net worth & account balances...".into(),
        "get_bills" => "Checking recurring bills & drift alerts...".into(),
        "get_mortgages" => "Inspecting mortgage statements & equity paydown...".into(),
        "get_investments" => "Analyzing investment holdings, performance & retirement plan...".into(),
        "get_paystubs" => "Summarizing paystubs & compensation...".into(),
        "get_taxes" => "Reviewing sanitized W-2, 1040 & IRS limit data...".into(),
        "get_rules_and_budgets" => "Checking category budgets, rules & inbox status...".into(),
        "navigate_ui" => {
            let label = args["label"].as_str().unwrap_or("view");
            format!("Navigating UI → {label}...")
        }
        _ => format!("Running {tool_name}..."),
    }
}
