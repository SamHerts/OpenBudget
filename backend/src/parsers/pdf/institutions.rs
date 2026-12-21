use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::parsers::pdf::{
    detect_account_last_four, detect_year_from_text, extract_money_tokens,
    extract_period_end_date, first_date_after_label, first_money_after_label, fmt_cents,
    resolve_statement_row_date, ActivityRows,
};
use crate::parsers::{
    compute_tx_dedup_hash, parse_date_flexible, parse_money_cents, ParsedDocument,
    StagedTransaction,
};
use crate::rules::normalize_merchant_name;

static UWCU_ACCT_HDR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^([A-Z][A-Z\s]+(?:CHECKING|SAVINGS))\s*\r?\n\s*(\d{5,})\b").unwrap()
});
static UWCU_DEP_SUM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)(?:REWARDS\s+CHECKING|CHECKING|SAVINGS)\s+\d{5,}\s+([\d,]+\.\d{2})").unwrap()
});
static UWCU_TWO_COL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(\d{1,2}/\d{1,2})\s+(.+?)\s{2,}([\-+]?(?:[\d,]*\.\d{2})-?)\s{2,}([\-+]?[\d,]+\.\d{2}-?)\s*$",
    )
    .unwrap()
});
static AMEX_LAST_FOUR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:account|card)\s+ending\s+(?:\d+-)?\d*(\d{4})\b").unwrap()
});
static AMEX_TX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(\d{2}/\d{2}/\d{2})\*?\s+(.+?)\s{2,}(-?\$[\d,]+\.\d{2})\s*$").unwrap()
});
static AMEX_TYPE_FX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s{2,}(?:Pay\s+Over\s+Time|Pay\s+In\s+Full)(?:\s+[\d.,]+)?\s*$").unwrap()
});
static AMEX_TRAILING_FX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s{2,}(?:\d{1,3}(?:[.,]\d{3})*|\d+)[.,]\d{2}\s*$").unwrap());
static UWCU_VISA_LAST_FOUR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)account\s*number\s*:\s*(?:[xX*\d]{4}[\s\-]*)+(\d{4})\b").unwrap()
});
static UWCU_VISA_TX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(\d{2}/\d{2})\s+(\d{2}/\d{2})\s+(?:([A-Z0-9]{10,26})\s+)?(.+?)\s+([\-+]?[\d,]+\.\d{2})\s*$",
    )
    .unwrap()
});
static ALLY_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(\d{2}/\d{2}/\d{4})\s{2,}(\S.*?)\s{2,}(-?\$[\d,]+\.\d{2})\s+(-?\$[\d,]+\.\d{2})\s+(-?\$[\d,]+\.\d{2})\s*$",
    )
    .unwrap()
});
static ALLY_BALANCE_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(\d{2}/\d{2}/\d{4})\s{2,}(Beginning|Ending)\s+Balance\s+(-?\$[\d,]+\.\d{2})\s*$")
        .unwrap()
});
static ALLY_ACCOUNT_NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Account\s+Number:\s*x{3,}(\d{4})\b").unwrap());
static ALLY_PRODUCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Product:\s*(.+?)\s{2,}").unwrap());

static M1_HYSA_CELL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(\d{4}-\d{2}-\d{2})\s+([A-Za-z][^$\r\n]{1,65}?)\s{2,}([\-+]?\$?\(?[\d,]+\.\d{2}\)?)",
    )
    .unwrap()
});

pub(super) fn parse_uwcu_statement(text: &str) -> ParsedDocument {
    let year = detect_year_from_text(text).or_else(|| Some(crate::date_util::current_year()));
    let statement_date = first_date_after_label(text, &["statement date"], year)
        .or_else(|| extract_period_end_date(text));

    // Extract account heading & account number (e.g. "REWARDS CHECKING\n    555012345")
    let (acct_label, acct_type, last_four) = if let Some(cap) = UWCU_ACCT_HDR_RE.captures(text) {
        let lbl = cap[1].trim();
        let num = cap[2].trim();
        let l4 = num[num.len().saturating_sub(4)..].to_string();
        let atype = if lbl.to_uppercase().contains("SAVINGS") {
            "savings"
        } else {
            "checking"
        };
        (format!("UWCU {}", normalize_merchant_name(lbl)), atype.to_string(), Some(l4))
    } else {
        ("UWCU Checking".to_string(), "checking".to_string(), None)
    };

    // Extract ending balance from DEPOSIT ACCOUNT SUMMARY or Checking Account Summary
    let mut ending_balance: Option<i64> = None;
    if let Some(cap) = UWCU_DEP_SUM_RE.captures(text) {
        ending_balance = parse_money_cents(&cap[1]);
    }
    if ending_balance.is_none() {
        // Checking Account Summary numeric row has 5 columns: Beginning, Deposits, Dividends, Withdrawals, Service Charge, Ending
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.contains("Beginning") && line.contains("Ending") {
                for next in lines.iter().skip(i + 1).take(4) {
                    let nums = extract_money_tokens(next);
                    if nums.len() >= 5 {
                        ending_balance = nums.last().copied();
                        break;
                    }
                }
            }
        }
    }

    // Two-column transaction rows: "  11/02 ACH:METRO UTIL BOARD -CUB PAYMNT   141.00-   9,069.38"
    // Also handles leading-dot dividends: "  11/30 DIVIDEND PAID   .26   6,481.27"

    let mut transactions = Vec::new();
    let mut seen: HashMap<(String, i64, String), usize> = HashMap::new();

    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.contains("balance forward") || lower.contains("date_activity") {
            continue;
        }
        if let Some(cap) = UWCU_TWO_COL_RE.captures(line) {
            let Some(tx_date) = parse_date_flexible(&cap[1], year) else {
                continue;
            };
            let raw_desc = cap[2].trim().to_string();
            let Some(amt) = parse_money_cents(&cap[3]) else {
                continue;
            };
            let desc_lower = raw_desc.to_lowercase();
            let is_transfer = desc_lower.contains("visa payment")
                || desc_lower.contains("credit crd")
                || desc_lower.contains("amex epayment");
            let key = (tx_date.clone(), amt, desc_lower);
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
                is_transfer,
                external_tx_id: None,
                dedup_hash,
                is_duplicate: false,
                include: true,
                notes: String::new(),
            });
        }
    }

    ParsedDocument {
        document_kind: "statement".to_string(),
        parser_used: "UW Credit Union Statement Parser".to_string(),
        detected_institution: Some("UW Credit Union".to_string()),
        detected_account_last_four: last_four,
        suggested_account_name: Some(acct_label),
        suggested_account_type: Some(acct_type),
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
        warnings: Vec::new(),
    }
}

/// Deterministic parser for American Express Credit/Charge Card PDF statements
/// (including Screen Reader Optimized Platinum/Gold/Blue Cash statements).
pub(super) fn parse_amex_statement(text: &str) -> ParsedDocument {
    let year = detect_year_from_text(text).or_else(|| Some(crate::date_util::current_year()));
    let statement_date = first_date_after_label(
        text,
        &["closing date", "statement closing date"],
        year,
    );
    // Use top-level Payment Summary "New Balance" (not the "Pay In Full -> Equals New Balance $0.00" sub-bucket)
    let ending_balance = first_money_after_label(text, &[r"^\s*new\s+balance", "new balance"]);
    let last_four = AMEX_LAST_FOUR_RE
        .captures(text)
        .map(|c| c[1].to_string())
        .or_else(|| detect_account_last_four(text));

    let head_lower: String = text
        .lines()
        .take(15)
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    let suggested_name = if head_lower.contains("platinum card") {
        "American Express Platinum"
    } else if head_lower.contains("gold card") {
        "American Express Gold"
    } else if head_lower.contains("blue cash") {
        "American Express Blue Cash"
    } else if head_lower.contains("green card") {
        "American Express Green"
    } else if head_lower.contains("delta skymiles") {
        "American Express Delta SkyMiles"
    } else {
        "American Express"
    };

    #[derive(Copy, Clone, PartialEq)]
    enum AmexSection {
        None,
        Payments,
        Credits,
        Charges,
        Fees,
        Interest,
    }

    // Amex rows start with MM/DD/YY (with optional posting-date asterisk '*') and end with USD -$1,234.56 / $1,234.56.
    // Anchoring specifically on the trailing '$' amount guarantees we NEVER mistake the Foreign Spend column (e.g. "9,812.00" HUF) for USD!

    let mut section = AmexSection::None;
    let mut transactions = Vec::new();
    let mut seen: HashMap<(String, i64, String), usize> = HashMap::new();

    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();

        if lower == "payments details" {
            section = AmexSection::Payments;
            continue;
        }
        if lower == "credits details" {
            section = AmexSection::Credits;
            continue;
        }
        if lower == "new charges details" {
            section = AmexSection::Charges;
            continue;
        }
        if lower == "fees" {
            section = AmexSection::Fees;
            continue;
        }
        if lower == "interest charged" {
            section = AmexSection::Interest;
            continue;
        }
        if lower.starts_with("about trailing interest")
            || lower.starts_with("interest charge calculation")
            || lower.starts_with("information on pay over time")
            || lower.starts_with("important information")
        {
            section = AmexSection::None;
            continue;
        }

        if section == AmexSection::None {
            continue;
        }

        let Some(cap) = AMEX_TX_RE.captures(line) else {
            continue;
        };
        let Some(tx_date) = parse_date_flexible(&cap[1], year) else {
            continue;
        };
        let Some(raw_pdf_amt) = parse_money_cents(&cap[3]) else {
            continue;
        };
        if raw_pdf_amt == 0 {
            continue;
        }

        // Clean description by removing the Type ("Pay Over Time" / "Pay In Full") and Foreign Spend columns
        let mid = cap[2].trim();
        let cleaned = AMEX_TYPE_FX_RE.replace(mid, "");
        let cleaned = AMEX_TRAILING_FX_RE.replace(cleaned.trim(), "");
        let raw_desc = cleaned
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        // Amex PDF convention: positive = charge/fee (expense -> negative),
        // negative = payment/credit (inflow -> positive).
        let amt = -raw_pdf_amt;

        let desc_lower = raw_desc.to_lowercase();
        let is_transfer = section == AmexSection::Payments
            || desc_lower.contains("payment received")
            || desc_lower.contains("payment - thank you")
            || desc_lower.contains("payment thank you");

        let key = (tx_date.clone(), amt, desc_lower);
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
            is_transfer,
            external_tx_id: None,
            dedup_hash,
            is_duplicate: false,
            include: true,
            notes: String::new(),
        });
    }

    ParsedDocument {
        document_kind: "statement".to_string(),
        parser_used: "American Express Statement Parser".to_string(),
        detected_institution: Some("American Express".to_string()),
        detected_account_last_four: last_four,
        suggested_account_name: Some(suggested_name.to_string()),
        suggested_account_type: Some("credit_card".to_string()),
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
        warnings: Vec::new(),
    }
}

/// Deterministic parser for UW Credit Union Visa Credit Card statements (e.g. Visa Signature Rewards).
pub(super) fn parse_uwcu_visa_statement(text: &str, filename: &str) -> ParsedDocument {
    let year = detect_year_from_text(text).or_else(|| Some(crate::date_util::current_year()));
    let statement_date = first_date_after_label(
        text,
        &["statement closing date", "closing date"],
        year,
    );
    let closing_naive = statement_date
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());

    let ending_balance = first_money_after_label(text, &["= new balance", "new balance"]);
    let last_four = UWCU_VISA_LAST_FOUR_RE
        .captures(text)
        .map(|c| c[1].to_string())
        .or_else(|| detect_account_last_four(text));

    let lower_all = format!("{}\n{}", filename.to_lowercase(), text.to_lowercase());
    let suggested_name = if lower_all.contains("visasignature")
        || lower_all.contains("visa signature")
        || text.contains("SIGA")
    {
        "UWCU Visa Signature"
    } else {
        "UWCU Credit Card"
    };

    // Rows under TRANSACTIONS / INTEREST CHARGED:
    //   "11/04   11/05   1234567N890ABCDEF   Sunrise Coffee 800-5550100 TN     8.08"
    //   "11/21   11/21   7000001NN00BB01CC   PAYMENT - THANK YOU            -1,512.40"
    //   "11/19   11/19                       BALANCE TRANSFER FEE *INTEREST*    99.00"

    let mut transactions = Vec::new();
    let mut seen: HashMap<(String, i64, String), usize> = HashMap::new();

    for line in text.lines() {
        let Some(cap) = UWCU_VISA_TX_RE.captures(line) else {
            continue;
        };
        let Some(tx_date) = resolve_statement_row_date(&cap[1], closing_naive, year) else {
            continue;
        };
        let post_date = resolve_statement_row_date(&cap[2], closing_naive, year);
        let ref_num = cap.get(3).map(|m| m.as_str().trim().to_string());
        let raw_desc = cap[4].trim().to_string();
        let Some(raw_pdf_amt) = parse_money_cents(&cap[5]) else {
            continue;
        };

        // Skip $0.00 boilerplate lines ("Interest Charge on Purchases 0.00", etc.)
        if raw_pdf_amt == 0 {
            continue;
        }

        // Credit card PDF convention: positive = charge/fee (expense -> negative),
        // negative = payment/refund credit (inflow -> positive).
        let amt = -raw_pdf_amt;

        let desc_lower = raw_desc.to_lowercase();
        let is_transfer = desc_lower.contains("payment - thank you")
            || desc_lower.contains("payment thank you")
            || desc_lower.contains("online payment")
            || desc_lower.contains("autopay payment")
            || (desc_lower.contains("balance transfer")
                && !desc_lower.contains("fee")
                && !desc_lower.contains("interest"));

        let key = (tx_date.clone(), amt, desc_lower);
        let occ = *seen.entry(key).and_modify(|c| *c += 1).or_insert(0);
        let dedup_hash = compute_tx_dedup_hash(&tx_date, amt, &raw_desc, occ);

        transactions.push(StagedTransaction {
            tx_date,
            post_date,
            merchant: normalize_merchant_name(&raw_desc),
            raw_description: raw_desc,
            amount_cents: amt,
            category_id: None,
            category_name: None,
            is_transfer,
            external_tx_id: ref_num,
            dedup_hash,
            is_duplicate: false,
            include: true,
            notes: String::new(),
        });
    }

    ParsedDocument {
        document_kind: "statement".to_string(),
        parser_used: "UW Credit Union Visa Credit Card Parser".to_string(),
        detected_institution: Some("UW Credit Union".to_string()),
        detected_account_last_four: last_four,
        suggested_account_name: Some(suggested_name.to_string()),
        suggested_account_type: Some("credit_card".to_string()),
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
        warnings: Vec::new(),
    }
}

/// Deterministic parser for M1 Finance High-Yield Cash Account (HYSA) statements.
pub(super) fn parse_m1_hysa_statement(text: &str) -> ParsedDocument {
    let statement_date = extract_period_end_date(text);
    let last_four = detect_account_last_four(text);
    let ending_balance = first_money_after_label(text, &["closing balance"]);

    // Page 2 Activity prints transactions in 1 OR 2 columns side-by-side on the same line:
    // " 2026-11-02  Instant transfer from M1 Borrow  $2,000.00   2026-11-30  Interest application  $22.84"

    let mut transactions = Vec::new();
    let mut seen: HashMap<(String, i64, String), usize> = HashMap::new();

    // Only scan the Activity section (between "Activity" and "Terms and conditions")
    let mut in_activity = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.starts_with("activity") && !lower.contains("summary") {
            in_activity = true;
            continue;
        }
        if lower.starts_with("terms and conditions") {
            break;
        }
        if !in_activity {
            continue;
        }

        for cap in M1_HYSA_CELL_RE.captures_iter(line) {
            let tx_date = cap[1].to_string();
            let raw_desc = cap[2].trim().to_string();
            let Some(amt) = parse_money_cents(&cap[3]) else {
                continue;
            };
            let is_xfer = raw_desc.to_lowercase().contains("transfer");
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
                is_transfer: is_xfer,
                external_tx_id: None,
                dedup_hash,
                is_duplicate: false,
                include: true,
                notes: String::new(),
            });
        }
    }

    let document_kind = if transactions.is_empty() {
        "balance_statement"
    } else {
        "statement"
    };

    ParsedDocument {
        document_kind: document_kind.to_string(),
        parser_used: "M1 Finance Cash Account (HYSA) Parser".to_string(),
        detected_institution: Some("M1 Finance".to_string()),
        detected_account_last_four: last_four,
        suggested_account_name: Some("M1 High-Yield Cash Account".to_string()),
        suggested_account_type: Some("savings".to_string()),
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
        warnings: Vec::new(),
    }
}


/// Deterministic parser for Ally Bank deposit statements (savings, checking, money market).
///
/// Reads every row of each account's Activity table, joining the indented lines under a
/// row ("Requested transfer to ...", "M1 Cash Acct Deposit") into its description, and
/// checks that the rows add up: each row's running balance, and beginning balance plus
/// all rows equal to the ending balance. Rows other than interest and fees are transfers.
pub(super) fn parse_ally_statement(text: &str) -> ParsedDocument {
    let mut warnings = Vec::new();
    let mut rows = ActivityRows::default();
    let mut beginning: Option<i64> = None;
    let mut ending: Option<i64> = None;
    let mut ending_date: Option<String> = None;
    let mut running: Option<i64> = None;
    let mut balance_breaks = 0usize;

    // (date, first line, continuation lines, amount)
    let mut pending: Option<(String, String, Vec<String>, i64)> = None;
    let flush = |pending: &mut Option<(String, String, Vec<String>, i64)>,
                     rows: &mut ActivityRows| {
        let Some((date, head, cont, amount)) = pending.take() else {
            return;
        };
        let detail = cont.join(" ");
        let raw = if detail.is_empty() {
            head.clone()
        } else {
            format!("{head} {detail}")
        };
        let lower = raw.to_lowercase();
        let is_transfer = !(lower.contains("interest") || lower.contains("fee"));
        // The detail line names the counterparty; the head is only the rail ("ACH Withdrawal").
        let merchant_src = cont.first().cloned().unwrap_or(head);
        rows.push(date, normalize_merchant_name(&merchant_src), raw, amount, is_transfer, None);
    };

    let mut in_activity = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("activity") || trimmed.to_lowercase().starts_with("activity (") {
            in_activity = true;
            continue;
        }
        if !in_activity {
            continue;
        }
        if let Some(cap) = ALLY_BALANCE_ROW_RE.captures(line) {
            flush(&mut pending, &mut rows);
            let Some(bal) = parse_money_cents(&cap[3]) else {
                continue;
            };
            if cap[2].eq_ignore_ascii_case("beginning") {
                beginning.get_or_insert(bal);
                running = Some(bal);
            } else {
                ending = Some(bal);
                ending_date = parse_date_flexible(&cap[1], None);
                in_activity = false;
            }
            continue;
        }
        if let Some(cap) = ALLY_ROW_RE.captures(line) {
            flush(&mut pending, &mut rows);
            let (Some(date), Some(credit), Some(debit), Some(bal)) = (
                parse_date_flexible(&cap[1], None),
                parse_money_cents(&cap[3]),
                parse_money_cents(&cap[4]),
                parse_money_cents(&cap[5]),
            ) else {
                continue;
            };
            // Debits print as "-$1,500.00"; tolerate a debit printed without its sign.
            let amount = credit.abs() - debit.abs();
            if let Some(prev) = running
                && prev + amount != bal
            {
                balance_breaks += 1;
            }
            running = Some(bal);
            pending = Some((date, cap[2].trim().to_string(), Vec::new(), amount));
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut pending, &mut rows);
            continue;
        }
        if let Some((_, _, cont, _)) = pending.as_mut() {
            cont.push(trimmed.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    flush(&mut pending, &mut rows);

    ending = ending.or_else(|| first_money_after_label(text, &["ending balance, as of [0-9/]+"]));
    let statement_date =
        ending_date.or_else(|| first_date_after_label(text, &["ending balance, as of"], None));

    if let (Some(b), Some(e)) = (beginning, ending) {
        let total = rows.total();
        if b + total != e {
            warnings.push(format!(
                "Activity does not add up: beginning balance {} plus {} of activity is {}, but the statement ends at {}. Some rows may be missing.",
                fmt_cents(b),
                fmt_cents(total),
                fmt_cents(b + total),
                fmt_cents(e)
            ));
        }
    } else {
        warnings.push("Could not find the Activity table's beginning and ending balances; activity was not checked.".to_string());
    }
    if balance_breaks > 0 {
        warnings.push(format!(
            "{balance_breaks} activity row(s) do not match the running balance column."
        ));
    }

    let accounts: std::collections::BTreeSet<String> = ALLY_ACCOUNT_NUMBER_RE
        .captures_iter(text)
        .map(|c| c[1].to_string())
        .collect();
    if accounts.len() > 1 {
        warnings.push(format!(
            "This combined statement covers {} accounts; all their activity is staged into the one account selected here.",
            accounts.len()
        ));
    }
    let product = ALLY_PRODUCT_RE
        .captures(text)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_else(|| "Savings Account".to_string());
    let account_type = if product.to_lowercase().contains("checking") {
        "checking"
    } else {
        "savings"
    };

    ParsedDocument {
        document_kind: "statement".to_string(),
        parser_used: "Ally Bank Statement Parser".to_string(),
        detected_institution: Some("Ally Bank".to_string()),
        detected_account_last_four: accounts.into_iter().next(),
        suggested_account_name: Some(format!("Ally {product}")),
        suggested_account_type: Some(account_type.to_string()),
        statement_date,
        ending_balance_cents: ending,
        transactions: rows.rows,
        warnings,
        ..ParsedDocument::default()
    }
}
