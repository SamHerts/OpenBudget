pub mod csv_parser;
pub mod detector;
pub mod filename;
pub mod ofx_parser;
pub mod pdf;

use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

static SSN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{3}-\d{2}-\d{4}\b").unwrap());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedTransaction {
    pub tx_date: String, // YYYY-MM-DD
    pub post_date: Option<String>,
    pub merchant: String,
    pub raw_description: String,
    pub amount_cents: i64, // negative = expense/outflow, positive = income/inflow
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub is_transfer: bool,
    pub external_tx_id: Option<String>,
    pub dedup_hash: String,
    pub is_duplicate: bool,
    pub include: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaystubLineItem {
    pub label: String,
    pub group: String, // earnings, taxes, pretax, posttax, employer
    pub amount_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedPaystub {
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
    pub line_items: Vec<PaystubLineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedBill {
    pub vendor: String,
    pub due_date: Option<String>,
    pub billing_month: Option<String>,
    pub amount_due_cents: i64,
    pub account_number: Option<String>,
    pub matched_bill_id: Option<String>,
    pub mark_paid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedMortgage {
    pub statement_date: String,
    pub due_date: Option<String>,
    pub servicer: String,
    pub loan_number_last_four: Option<String>,
    pub unpaid_principal_cents: i64,
    pub escrow_balance_cents: i64,
    pub interest_rate_millipct: i64, // e.g. 5.990% -> 5990
    pub payment_due_cents: i64,
    pub principal_due_cents: i64,
    pub interest_due_cents: i64,
    pub escrow_due_cents: i64,
    pub ytd_principal_cents: i64,
    pub ytd_interest_cents: i64,
    pub ytd_escrow_cents: i64,
    pub matched_bill_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedW2 {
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedTaxReturn {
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedHolding {
    pub symbol: String,
    pub name: String,
    pub asset_class: String, // us_equity, intl_equity, fixed_income, real_estate, commodities, cash, other
    pub quantity: f64,
    pub price_cents: i64,
    pub market_value_cents: i64,
    pub cost_basis_cents: Option<i64>,
    pub unrealized_gain_cents: Option<i64>,
    pub prior_market_value_cents: Option<i64>,
    pub est_annual_income_cents: Option<i64>,
    pub yield_bps: Option<i64>,
    pub weight_bps: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedInvestmentStatement {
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
    pub holdings: Vec<StagedHolding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedDocument {
    pub document_kind: String, // statement, paystub, bill, balance_statement, mortgage, w2, tax_return, unknown
    pub parser_used: String,
    pub detected_institution: Option<String>,
    pub detected_account_last_four: Option<String>,
    #[serde(default)]
    pub suggested_account_name: Option<String>,
    #[serde(default)]
    pub suggested_account_type: Option<String>,
    pub statement_date: Option<String>,
    pub ending_balance_cents: Option<i64>,
    pub transactions: Vec<StagedTransaction>,
    pub paystub: Option<StagedPaystub>,
    pub bill: Option<StagedBill>,
    #[serde(default)]
    pub mortgage: Option<StagedMortgage>,
    #[serde(default)]
    pub w2: Option<StagedW2>,
    #[serde(default)]
    pub tax_return: Option<StagedTaxReturn>,
    #[serde(default)]
    pub investment_statement: Option<StagedInvestmentStatement>,
    pub csv_headers: Option<Vec<String>>,
    pub csv_sample_rows: Option<Vec<Vec<String>>>,
    pub warnings: Vec<String>,
}

impl ParsedDocument {
    /// Merge deterministic filename metadata into a parsed document.
    /// Document body values always take precedence for dates, balances, transactions, and institution;
    /// descriptive filenames enrich owner-qualified account names and act as clean fallbacks.
    pub fn apply_filename_hints(&mut self, hints: &filename::FilenameHints) {
        if let Some(ref fname_acct) = hints.suggested_account_name {
            // Prefer descriptive multi-word filename labels (e.g. "Jane M1 Roth IRA") over generic parser labels,
            // but don't let a bare 1-word label like "AmEx" overwrite a specific card name ("American Express Platinum").
            if self.suggested_account_name.is_none()
                || fname_acct.split_whitespace().count() >= 2
            {
                self.suggested_account_name = Some(fname_acct.clone());
            }
        }
        if self.suggested_account_type.is_none()
            && let Some(ref atype) = hints.suggested_account_type
        {
            self.suggested_account_type = Some(atype.clone());
        }
        if self.detected_institution.is_none()
            && let Some(ref inst) = hints.detected_institution
        {
            self.detected_institution = Some(inst.clone());
        }
        if self.detected_account_last_four.is_none()
            && let Some(ref l4) = hints.last_four
        {
            self.detected_account_last_four = Some(l4.clone());
        }
        if self.statement_date.is_none()
            && let Some(ref d) = hints.fallback_date
        {
            self.statement_date = Some(d.clone());
        }
        if (self.document_kind == "unknown"
            || (self.document_kind == "statement"
                && self.transactions.is_empty()
                && hints.document_kind.as_deref() == Some("balance_statement")))
            && let Some(ref k) = hints.document_kind
        {
            self.document_kind = k.clone();
        }
    }
}

impl Default for ParsedDocument {
    fn default() -> Self {
        Self {
            document_kind: "unknown".to_string(),
            parser_used: "none".to_string(),
            detected_institution: None,
            detected_account_last_four: None,
            suggested_account_name: None,
            suggested_account_type: None,
            statement_date: None,
            ending_balance_cents: None,
            transactions: Vec::new(),
            paystub: None,
            bill: None,
            mortgage: None,
            w2: None,
            tax_return: None,
            investment_statement: None,
            csv_headers: None,
            csv_sample_rows: None,
            warnings: Vec::new(),
        }
    }
}

/// Exact integer-cent money parser. Avoids floating-point rounding drift.
/// Supports: "$1,234.56", "-$45.00", "($45.00)", "$(2,731.60)", "45.20-", ".26", "120.00 CR"
pub fn parse_money_cents(raw: &str) -> Option<i64> {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return None;
    }

    let mut negative = false;
    let upper = s.to_uppercase();
    if upper.ends_with("DR") {
        negative = true;
        s = s[..s.len() - 2].trim().to_string();
    } else if upper.ends_with("CR") {
        s = s[..s.len() - 2].trim().to_string();
    }

    // Handle leading sign or currency symbol before accounting parens, e.g. "$(2,731.60)" or "-$45.00"
    loop {
        let before = s.clone();
        if let Some(stripped) = s.strip_prefix('-') {
            negative = !negative;
            s = stripped.trim().to_string();
        } else if let Some(stripped) = s.strip_prefix('+') {
            s = stripped.trim().to_string();
        } else if let Some(stripped) = s.strip_prefix('$') {
            s = stripped.trim().to_string();
        }
        if s == before {
            break;
        }
    }

    if s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        negative = !negative;
        s = s[1..s.len() - 1].trim().to_string();
    }

    if let Some(stripped) = s.strip_prefix('$') {
        s = stripped.trim().to_string();
    }
    if let Some(stripped) = s.strip_prefix('-') {
        negative = !negative;
        s = stripped.trim().to_string();
    }
    if let Some(stripped) = s.strip_suffix('-') {
        negative = !negative;
        s = stripped.trim().to_string();
    }

    // Remove currency symbols, spaces, and thousands commas
    let cleaned: String = s
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();

    if cleaned.is_empty() {
        return None;
    }

    let mut parts = cleaned.split('.');
    let dollars_str = parts.next()?;
    let cents_part = parts.next();
    if parts.next().is_some() {
        return None; // More than one decimal point
    }

    let dollars: i64 = if dollars_str.is_empty() {
        0
    } else {
        dollars_str.parse().ok()?
    };

    let cents: i64 = match cents_part {
        None | Some("") => 0,
        Some(c) if c.len() == 1 => c.parse::<i64>().ok()? * 10,
        Some(c) if c.len() == 2 => c.parse::<i64>().ok()?,
        Some(c) => {
            // Round to nearest cent if >2 decimal places
            let first_two: i64 = c[..2].parse().ok()?;
            let third: u32 = c.chars().nth(2)?.to_digit(10)?;
            if third >= 5 {
                first_two + 1
            } else {
                first_two
            }
        }
    };

    let total = dollars.checked_mul(100)?.checked_add(cents)?;
    Some(if negative { -total } else { total })
}

/// Deterministic flexible date parser -> YYYY-MM-DD.
pub fn parse_date_flexible(raw: &str, default_year: Option<i32>) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    // Strip trailing time/timezone if ISO or OFX format
    let date_token = if s.len() >= 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
        // `get` avoids a panic when byte 10 falls inside a multibyte character.
        s.get(..10).unwrap_or(s)
    } else {
        s
    };

    let formats = [
        "%Y-%m-%d",
        "%m/%d/%Y",
        "%m-%d-%Y",
        "%m/%d/%y",
        "%m-%d-%y",
        "%Y/%m/%d",
        "%b %d, %Y",
        "%B %d, %Y",
        "%b %d %Y",
        "%B %d %Y",
        "%d %b %Y",
        "%d-%b-%Y",
    ];

    // Normalize ALL-CAPS month names like "SEPTEMBER 30, 2026" -> "September 30, 2026"
    let normalized_case = date_token
        .split_whitespace()
        .map(|w| {
            if w.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                let mut ch = w.chars();
                match ch.next() {
                    Some(first) => {
                        let rest: String = ch.map(|c| c.to_ascii_lowercase()).collect();
                        format!("{}{}", first.to_ascii_uppercase(), rest)
                    }
                    None => String::new(),
                }
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    for fmt in formats {
        if let Ok(d) = NaiveDate::parse_from_str(&normalized_case, fmt)
            && (1970..=2100).contains(&d.year())
        {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }

    // OFX YYYYMMDD...
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 8
        && let Ok(d) = NaiveDate::parse_from_str(&digits[..8], "%Y%m%d")
    {
        return Some(d.format("%Y-%m-%d").to_string());
    }

    // Short MM/DD or M/D or "Nov 05" -> infer year from statement period or current year
    let year = default_year.unwrap_or_else(crate::date_util::current_year);
    let with_year_slash = format!("{date_token}/{year}");
    if let Ok(d) = NaiveDate::parse_from_str(&with_year_slash, "%m/%d/%Y") {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    let with_year_space = format!("{date_token} {year}");
    for fmt in ["%b %d %Y", "%B %d %Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(&with_year_space, fmt) {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }

    None
}

pub fn compute_tx_dedup_hash(
    tx_date: &str,
    amount_cents: i64,
    raw_description: &str,
    occurrence: usize,
) -> String {
    let normalized = raw_description
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut hasher = Sha256::new();
    hasher.update(format!("{tx_date}|{amount_cents}|{normalized}|{occurrence}").as_bytes());
    hex::encode(hasher.finalize())
}

/// Scrub hyphenated 9-digit SSNs (NNN-NN-NNNN) before persisting extracted_text in SQLite.
pub fn redact_sensitive_pii(text: &str) -> String {
    SSN_RE.replace_all(text, "[REDACTED-SSN]").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_money_cents() {
        assert_eq!(parse_money_cents("$1,234.56"), Some(123_456));
        assert_eq!(parse_money_cents("-$45.20"), Some(-4_520));
        assert_eq!(parse_money_cents("($45.20)"), Some(-4_520));
        assert_eq!(parse_money_cents("$(2,731.60)"), Some(-273_160));
        assert_eq!(parse_money_cents("120.00-"), Some(-12_000));
        assert_eq!(parse_money_cents(".26"), Some(26));
        assert_eq!(parse_money_cents(".24-"), Some(-24));
        assert_eq!(parse_money_cents("99.99 CR"), Some(9_999));
        assert_eq!(parse_money_cents("99.99 DR"), Some(-9_999));
        assert_eq!(parse_money_cents("0.05"), Some(5));
        assert_eq!(parse_money_cents(""), None);
    }

    #[test]
    fn test_parse_date_flexible() {
        assert_eq!(
            parse_date_flexible("2026-11-05", None),
            Some("2026-11-05".to_string())
        );
        assert_eq!(
            parse_date_flexible("11/5/2026", None),
            Some("2026-11-05".to_string())
        );
        assert_eq!(
            parse_date_flexible("11/05/26", None),
            Some("2026-11-05".to_string())
        );
        assert_eq!(
            parse_date_flexible("SEPTEMBER 30, 2026", None),
            Some("2026-09-30".to_string())
        );
        assert_eq!(
            parse_date_flexible("November 30, 2026", None),
            Some("2026-11-30".to_string())
        );
        assert_eq!(
            parse_date_flexible("20261105120000[-5:EST]", None),
            Some("2026-11-05".to_string())
        );
        assert_eq!(
            parse_date_flexible("Nov 05", Some(2026)),
            Some("2026-11-05".to_string())
        );
        assert_eq!(
            parse_date_flexible("11/05", Some(2026)),
            Some("2026-11-05".to_string())
        );
    }
}
