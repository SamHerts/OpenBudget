use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::db::models::ParserProfile;
use crate::parsers::pdf::{
    detect_account_last_four, detect_institution, detect_year_from_text, extract_period_end_date,
    first_date_after_label, first_money_after_label, resolve_statement_row_date,
    PdfRegexTemplate,
};
use crate::parsers::{
    compute_tx_dedup_hash, parse_date_flexible, parse_money_cents, ParsedDocument, StagedBill,
    StagedTransaction,
};
use crate::rules::normalize_merchant_name;

static TWO_COL_TX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*((?:\d{1,2}/\d{1,2}(?:/\d{2,4})?)|(?:(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{1,2}))\s+(.+?)\s{2,}([\-+]?\(?\$?\s*(?:[\d,]*\.\d{2})\)?-?(?:\s*(?:CR|DR))?)\s{2,}([\-+]?\(?\$?\s*[\d,]+\.\d{2}\)?-?)\s*$",
    )
    .unwrap()
});

static SINGLE_COL_TX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*((?:\d{1,2}/\d{1,2}(?:/\d{2,4})?)|(?:(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{1,2}))\s+(?:(?:\d{1,2}/\d{1,2}(?:/\d{2,4})?)\s+)?(.+?)\s{2,}([\-+]?\(?\$?\s*(?:[0-9]{1,3}(?:,[0-9]{3})+|\d+)\.[0-9]{2}\)?-?(?:\s*(?:CR|DR))?)\s*$",
    )
    .unwrap()
});

pub(super) fn parse_with_custom_template(
    text: &str,
    profile: &ParserProfile,
    tmpl: &PdfRegexTemplate,
) -> ParsedDocument {
    let year = detect_year_from_text(text);
    let doc_kind = match profile.format.as_str() {
        "pdf_paystub" => "paystub",
        "pdf_bill" => "bill",
        _ => "statement",
    };

    let mut doc = ParsedDocument {
        document_kind: doc_kind.to_string(),
        parser_used: format!("Custom PDF Template: {}", profile.name),
        detected_institution: (!profile.institution.is_empty())
            .then(|| profile.institution.clone()),
        detected_account_last_four: detect_account_last_four(text),
        ..Default::default()
    };

    if let Some(ref dr) = tmpl.date_regex
        && let Ok(re) = Regex::new(dr)
        && let Some(cap) = re.captures(text)
        && let Some(m) = cap.get(1)
    {
        doc.statement_date = parse_date_flexible(m.as_str(), year);
    }

    if let Some(ref br) = tmpl.balance_regex
        && let Ok(re) = Regex::new(br)
        && let Some(cap) = re.captures(text)
        && let Some(m) = cap.get(1)
    {
        doc.ending_balance_cents = parse_money_cents(m.as_str());
    }

    if let Some(ref tr) = tmpl.transaction_regex
        && let Ok(re) = Regex::new(tr)
    {
        let mut seen: HashMap<(String, i64, String), usize> = HashMap::new();
        for cap in re.captures_iter(text) {
            let Some(d) = cap.get(1).and_then(|m| parse_date_flexible(m.as_str(), year)) else {
                continue;
            };
            let Some(desc) = cap.get(2).map(|m| m.as_str().trim().to_string()) else {
                continue;
            };
            let Some(mut amt) = cap.get(3).and_then(|m| parse_money_cents(m.as_str())) else {
                continue;
            };
            if tmpl.invert_sign {
                amt = -amt;
            }
            let key = (d.clone(), amt, desc.to_lowercase());
            let occ = *seen.entry(key).and_modify(|c| *c += 1).or_insert(0);
            let dedup_hash = compute_tx_dedup_hash(&d, amt, &desc, occ);
            doc.transactions.push(StagedTransaction {
                tx_date: d,
                post_date: None,
                merchant: normalize_merchant_name(&desc),
                raw_description: desc,
                amount_cents: amt,
                category_id: None,
                category_name: None,
                is_transfer: false,
                external_tx_id: None,
                dedup_hash,
                is_duplicate: false,
                include: true,
                notes: String::new(),
            });
        }
    }

    doc
}


pub fn parse_bill_text(text: &str, filename: &str) -> ParsedDocument {
    let year = detect_year_from_text(text);
    let due_date = first_date_after_label(
        text,
        &["payment due date", "due date", "pay by", "due by", "statement date"],
        year,
    );
    let amount_due = first_money_after_label(
        text,
        &[
            "total amount due",
            "amount due",
            "total due",
            "new charges",
            "balance due",
            "total current charges",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);

    let vendor = text
        .lines()
        .map(str::trim)
        .find(|line| {
            line.len() >= 3
                && line.len() <= 60
                && !line.to_lowercase().contains("statement")
                && !line.to_lowercase().contains("invoice")
                && !line.to_lowercase().contains("page 1")
        })
        .unwrap_or(filename)
        .to_string();

    let billing_month = due_date
        .as_deref()
        .map(|d| d.chars().take(7).collect::<String>())
        .or_else(|| Some(crate::date_util::current_ym()));

    let mut warnings = Vec::new();
    if amount_due == 0 {
        warnings.push(
            "Could not detect Amount Due automatically; enter it in the review pane.".to_string(),
        );
    }

    ParsedDocument {
        document_kind: "bill".to_string(),
        parser_used: "Deterministic Monthly Bill Parser".to_string(),
        detected_institution: Some(vendor.clone()),
        detected_account_last_four: detect_account_last_four(text),
        suggested_account_name: None,
        suggested_account_type: None,
        statement_date: due_date.clone(),
        ending_balance_cents: None,
        transactions: Vec::new(),
        paystub: None,
        bill: Some(StagedBill {
            vendor,
            due_date,
            billing_month,
            amount_due_cents: amount_due,
            account_number: detect_account_last_four(text),
            matched_bill_id: None,
            mark_paid: false,
        }),
        mortgage: None,
        w2: None,
        tax_return: None,
        investment_statement: None,
        csv_headers: None,
        csv_sample_rows: None,
        warnings,
    }
}

pub fn parse_statement_text(text: &str, _filename: &str) -> ParsedDocument {
    let year = detect_year_from_text(text).or_else(|| Some(crate::date_util::current_year()));
    let institution = detect_institution(text);
    let last_four = detect_account_last_four(text);

    let statement_date = extract_period_end_date(text).or_else(|| {
        first_date_after_label(
            text,
            &[
                "statement closing date",
                "closing date",
                "statement date",
                "period ending",
                "as of",
            ],
            year,
        )
    });

    // Yearless row dates are anchored to the closing date (see C11 in Issues.md).
    let closing_naive = statement_date
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());

    let ending_balance = first_money_after_label(
        text,
        &[
            "new balance",
            "ending balance",
            "closing balance",
            "total portfolio value",
            "ending account value",
            "total account value",
            "your account value",
            "ending value",
            "current balance",
        ],
    );

    let lower_full = text.to_lowercase();
    let is_credit_card = lower_full.contains("credit limit")
        || lower_full.contains("minimum payment")
        || lower_full.contains("new balance")
        || lower_full.contains("annual percentage rate");

    // First try two-column [Amount] [Running Balance] rows (common on checking/savings PDFs)

    #[derive(Copy, Clone, PartialEq)]
    enum SectionSign {
        Unknown,
        Expense,
        Credit,
    }

    let mut section = if is_credit_card {
        SectionSign::Expense
    } else {
        SectionSign::Unknown
    };

    let mut transactions = Vec::new();
    let mut seen: HashMap<(String, i64, String), usize> = HashMap::new();

    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();

        if lower.starts_with("total ") {
            continue;
        }

        if lower.contains("balance forward")
            || lower.contains("previous balance")
            || lower.contains("new balance")
            || lower.contains("ending balance")
            || lower.contains("beginning balance")
        {
            continue;
        }

        // Match transaction rows *before* section headers: descriptions such as
        // "Interest Charge on Purchases" or "POS DEBITS" would otherwise be
        // mistaken for headers, flipping the section and dropping the row.
        let matched = TWO_COL_TX_RE
            .captures(line)
            .map(|c| (c[1].to_string(), c[2].trim().to_string(), c[3].trim().to_string()))
            .or_else(|| {
                SINGLE_COL_TX_RE
                    .captures(line)
                    .map(|c| (c[1].to_string(), c[2].trim().to_string(), c[3].trim().to_string()))
            });

        if matched.is_none() {
            if lower.contains("payments and credits")
                || lower.contains("payments and other credits")
                || lower.contains("payments & other credits")
                || lower.contains("payments & credits")
                || lower.contains("deposits and additions")
                || lower.contains("deposits & credits")
                || lower == "payments"
                || lower == "deposits"
            {
                section = SectionSign::Credit;
            } else if lower.contains("purchases")
                || lower == "purchase"
                || lower.contains("new charges")
                || lower.contains("withdrawals")
                || lower.contains("checks paid")
                || lower.contains("debits")
                || lower.contains("fees charged")
            {
                section = SectionSign::Expense;
            }
            continue;
        }

        if let Some((raw_date, raw_desc, raw_amt_str)) = matched {
            let Some(tx_date) = resolve_statement_row_date(&raw_date, closing_naive, year) else {
                continue;
            };
            let Some(mut amt) = parse_money_cents(&raw_amt_str) else {
                continue;
            };

            let upper_amt = raw_amt_str.to_uppercase();
            let has_cr_dr = upper_amt.contains("CR") || upper_amt.contains("DR");
            let has_minus_or_parens = raw_amt_str.contains('-') || raw_amt_str.contains('(');
            let explicit_sign = has_cr_dr || has_minus_or_parens;

            if is_credit_card && has_minus_or_parens && !has_cr_dr {
                // Card statements mark payments/refunds/credits with a minus or
                // parentheses regardless of which section they appear in.
                amt = amt.abs();
            } else if !explicit_sign {
                match section {
                    SectionSign::Expense => amt = -amt.abs(),
                    SectionSign::Credit => amt = amt.abs(),
                    SectionSign::Unknown => {
                        if is_credit_card {
                            amt = -amt.abs();
                        }
                    }
                }
            }

            let key = (tx_date.clone(), amt, raw_desc.to_lowercase());
            let occ = *seen.entry(key).and_modify(|c| *c += 1).or_insert(0);
            let dedup_hash = compute_tx_dedup_hash(&tx_date, amt, &raw_desc, occ);

            transactions.push(StagedTransaction {
                tx_date,
                post_date: None,
                merchant: normalize_merchant_name(&raw_desc),
                raw_description: raw_desc,
                amount_cents: amt,
                category_id: None,
                category_name: None,
                is_transfer: false,
                external_tx_id: None,
                dedup_hash,
                is_duplicate: false,
                include: true,
                notes: String::new(),
            });
        }
    }

    let document_kind = if transactions.is_empty() && ending_balance.is_some() {
        "balance_statement"
    } else {
        "statement"
    };

    let suggested_type = if is_credit_card {
        Some("credit_card".to_string())
    } else {
        None
    };
    let suggested_name = institution.as_ref().map(|inst| {
        if is_credit_card {
            format!("{inst} Credit Card")
        } else {
            format!("{inst} Account")
        }
    });

    let mut warnings = Vec::new();
    if transactions.is_empty() && ending_balance.is_none() {
        warnings.push(
            "No transaction rows or ending balance matched deterministically. You can create a custom PDF regex template or use optional Gemini AI Assist."
                .to_string(),
        );
    }

    ParsedDocument {
        document_kind: document_kind.to_string(),
        parser_used: "Deterministic PDF Statement Layout Parser".to_string(),
        detected_institution: institution,
        detected_account_last_four: last_four,
        suggested_account_name: suggested_name,
        suggested_account_type: suggested_type,
        statement_date,
        ending_balance_cents: ending_balance,
        transactions,
        paystub: None,
        bill: None,
        mortgage: None,
        w2: None,
        tax_return: None,
        investment_statement: None,
        csv_headers: None,
        csv_sample_rows: None,
        warnings,
    }
}

