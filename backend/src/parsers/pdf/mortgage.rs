use std::sync::LazyLock;

use chrono::Utc;
use regex::Regex;

use crate::parsers::pdf::{
    detect_year_from_text, extract_money_tokens, first_date_after_label, first_money_after_label,
};
use crate::parsers::{ParsedDocument, StagedMortgage};

static LOAN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)loan\s*(?:number|#|no\.?)\s*[:#]?\s*[A-Za-z0-9xX*\-]*?(\d{4})\b").unwrap()
});
static RATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)interest\s+rate\s*[:\s]*(\d{1,2}\.\d{1,3})\s*%").unwrap());

/// Deterministic parser for CFPB-standard Mortgage Periodic Billing Statements
/// (PennyMac, Rocket Mortgage, Chase Home Lending, Mr. Cooper, Wells Fargo, etc.).
pub fn parse_mortgage_statement(text: &str) -> ParsedDocument {
    let year = detect_year_from_text(text);
    let statement_date = first_date_after_label(text, &["statement date", "billing date"], year)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());
    let due_date = first_date_after_label(text, &["payment due date", "due date"], year);

    let lower = text.to_lowercase();
    let servicer = if lower.contains("pennymac") {
        "PennyMac"
    } else if lower.contains("rocket mortgage") {
        "Rocket Mortgage"
    } else if lower.contains("mr. cooper") || lower.contains("mrcooper") {
        "Mr. Cooper"
    } else if lower.contains("freedom mortgage") {
        "Freedom Mortgage"
    } else if lower.contains("chase") && lower.contains("mortgage") {
        "Chase Home Lending"
    } else if lower.contains("wells fargo") {
        "Wells Fargo Home Mortgage"
    } else if lower.contains("shellpoint") {
        "Shellpoint Mortgage"
    } else if lower.contains("loancare") {
        "LoanCare"
    } else {
        "Mortgage Servicer"
    }
    .to_string();

    let last_four = LOAN_RE.captures(text).map(|c| c[1].to_string());

    let unpaid_principal = first_money_after_label(
        text,
        &[
            "unpaid principal balance",
            "outstanding principal",
            "principal balance",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);

    let escrow_balance = first_money_after_label(text, &["escrow balance"])
        .map(|v| v.abs())
        .unwrap_or(0);

    // Interest rate like "Interest Rate: 5.990%" -> 5990 millipercent
    let interest_rate_millipct = RATE_RE
        .captures(text)
        .and_then(|c| c[1].parse::<f64>().ok())
        .map(|r| (r * 1000.0).round() as i64)
        .unwrap_or(0);

    let payment_due = first_money_after_label(
        text,
        &[
            "regular monthly payment",
            "total amount due",
            "amount due",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);

    // Split text into "Contractual Amount Due" section vs "Past Payments Breakdown" section
    // so monthly Principal/Interest/Escrow don't collide with Past Payments Breakdown rows!
    let past_idx = lower.find("past payments breakdown");
    let due_section = match past_idx {
        Some(idx) => &text[..idx],
        None => text,
    };
    let past_section = past_idx.map(|idx| &text[idx..]).unwrap_or("");

    let principal_due = first_money_after_label(due_section, &[r"^\s*principal\s*:", r"\bprincipal\s*:"])
        .map(|v| v.abs())
        .unwrap_or(0);
    let interest_due = first_money_after_label(due_section, &[r"^\s*interest\s*:", r"\binterest\s*:"])
        .map(|v| v.abs())
        .unwrap_or(0);
    let escrow_due = first_money_after_label(
        due_section,
        &[r"escrow\s*\(taxes\s*(?:and|&)\s*insurance\)\s*:", r"\bescrow\s*:"],
    )
    .map(|v| v.abs())
    .unwrap_or(0);

    // Extract YTD column (2nd money value on each row under "Past Payments Breakdown")
    let mut ytd_principal = 0i64;
    let mut ytd_interest = 0i64;
    let mut ytd_escrow = 0i64;
    for line in past_section.lines().take(15) {
        let ll = line.to_lowercase();
        let nums = extract_money_tokens(line);
        if nums.len() >= 2 {
            if ll.contains("principal:") && ytd_principal == 0 {
                ytd_principal = nums[1].abs();
            } else if ll.contains("interest:") && ytd_interest == 0 {
                ytd_interest = nums[1].abs();
            } else if ll.contains("escrow") && ytd_escrow == 0 {
                ytd_escrow = nums[1].abs();
            }
        }
    }

    let suggested_name = if servicer == "Mortgage Servicer" {
        "Mortgage".to_string()
    } else {
        format!("{servicer} Mortgage")
    };

    let mut warnings = Vec::new();
    if unpaid_principal == 0 {
        warnings.push("Could not detect Unpaid Principal Balance automatically.".to_string());
    }

    ParsedDocument {
        document_kind: "mortgage".to_string(),
        parser_used: format!("{servicer} Mortgage Statement Parser"),
        detected_institution: Some(servicer.clone()),
        detected_account_last_four: last_four.clone(),
        suggested_account_name: Some(suggested_name),
        suggested_account_type: Some("mortgage".to_string()),
        statement_date: Some(statement_date.clone()),
        ending_balance_cents: (unpaid_principal > 0).then_some(unpaid_principal),
        transactions: Vec::new(),
        paystub: None,
        bill: None,
        mortgage: Some(StagedMortgage {
            statement_date,
            due_date,
            servicer,
            loan_number_last_four: last_four,
            unpaid_principal_cents: unpaid_principal,
            escrow_balance_cents: escrow_balance,
            interest_rate_millipct,
            payment_due_cents: payment_due,
            principal_due_cents: principal_due,
            interest_due_cents: interest_due,
            escrow_due_cents: escrow_due,
            ytd_principal_cents: ytd_principal,
            ytd_interest_cents: ytd_interest,
            ytd_escrow_cents: ytd_escrow,
            matched_bill_id: None,
        }),
        w2: None,
        tax_return: None,
        investment_statement: None,
        csv_headers: None,
        csv_sample_rows: None,
        warnings,
    }
}
