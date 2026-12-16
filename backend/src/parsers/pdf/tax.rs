use std::sync::LazyLock;

use chrono::{Datelike, Utc};
use regex::Regex;

use crate::parsers::pdf::{
    cached_regex, detect_institution, detect_year_from_text, extract_money_tokens,
};
use crate::parsers::{parse_money_cents, ParsedDocument, StagedTaxReturn, StagedW2};

static STMT_YR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)statement\s+(20[1-3]\d)\b").unwrap());
static FN_YR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(20[1-3]\d)\b").unwrap());
static BOX_START_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{1,2}\s+[A-Za-z]").unwrap());
static NEXT_BOX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[0-9]{1,2}\s+[A-Za-z]|Form\b|Copy\b|W-2\b)").unwrap());
static SPLIT_COL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{4,}").unwrap());
static SCHED_START_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:schedule\s+(?:[1-9]|a|b|c|d|e|f|h|j|r|se|8812)\b|form\s+(?:2\d{3}|4\d{3}|5\d{3}|6\d{3}|7\d{3}|8\d{3})\b)",
    )
    .unwrap()
});
static PLAIN_VAL_1040_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[^\r\n0-9]*\$?((?:\d{1,3}(?:,\d{3})+|\d+)(?:\.(?:\d{2})?)?)\s*$").unwrap()
});
static HEADER_YEAR_1040_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:u\.?s\.?\s+individual\s+income\s+tax\s+return\s+|form\s+1040\s*\(\s*)(20[1-3]\d)\b",
    )
    .unwrap()
});
static FILENAME_YEAR_1040_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(20[1-3]\d)\b").unwrap());
static SCHED_A_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^\s*schedule\s+a\b[\s\S]{0,200}itemized\s+deductions").unwrap()
});
static ITEMIZED_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:deduction\s+type\s*[:\-]\s*itemized|\[x\]\s*itemized)").unwrap()
});

pub fn parse_w2_text(text: &str, filename: &str) -> ParsedDocument {
    // Prefer explicit "Statement 20XX" or filename year (avoiding OMB/control numbers)
    let tax_year = FN_YR_RE
        .captures(filename)
        .and_then(|c| c[1].parse::<i64>().ok())
        .or_else(|| {
            STMT_YR_RE
                .captures(text)
                .and_then(|c| c[1].parse::<i64>().ok())
        })
        .or_else(|| detect_year_from_text(text).map(i64::from))
        .unwrap_or_else(|| (Utc::now().year() - 1) as i64);

    let lines: Vec<&str> = text.lines().collect();

    // Helper for standard IRS W-2 paired boxes (e.g. Box 1 left + Box 2 right, values on next non-empty line)
    let extract_pair = |left_pat: &str, right_pat: &str| -> (i64, i64) {
        let l_re = cached_regex(left_pat).unwrap();
        let r_re = cached_regex(right_pat).unwrap();

        for (i, line) in lines.iter().enumerate() {
            if l_re.is_match(line) && r_re.is_match(line) {
                // Standard IRS W-2 paired header: values sit on the next 1..=2 non-empty lines
                for next in lines.iter().skip(i + 1).take(3) {
                    let trimmed = next.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    // Stop if we already hit another labeled box row without finding numbers
                    if BOX_START_RE.is_match(trimmed) {
                        break;
                    }
                    let nums = extract_money_tokens(trimmed);
                    if nums.len() >= 2 {
                        return (nums[0].abs(), nums[1].abs());
                    } else if nums.len() == 1 {
                        return (nums[0].abs(), 0);
                    }
                }
            }
        }

        // Fallback: single-column label + value on the same line
        let same_line_val = |pat: &str| -> i64 {
            let re = cached_regex(pat).unwrap();
            for line in &lines {
                if re.is_match(line) {
                    let nums = extract_money_tokens(line);
                    if let Some(&first) = nums.first() {
                        return first.abs();
                    }
                }
            }
            0
        };

        (same_line_val(left_pat), same_line_val(right_pat))
    };

    let (box1, box2) = extract_pair(
        r"(?i)\b1\s+wages,\s*tips",
        r"(?i)\b2\s+federal\s+income\s+tax\s+withheld",
    );
    let (box3, box4) = extract_pair(
        r"(?i)\b3\s+social\s+security\s+wages",
        r"(?i)\b4\s+social\s+security\s+tax\s+withheld",
    );
    let (box5, box6) = extract_pair(
        r"(?i)\b5\s+medicare\s+wages",
        r"(?i)\b6\s+medicare\s+tax\s+withheld",
    );

    // State boxes 16 & 17 (values either on same line or next numeric line before next box label)
    let extract_single_box = |pat: &str| -> i64 {
        let re = cached_regex(pat).unwrap();
        for (i, line) in lines.iter().enumerate() {
            if re.is_match(line) {
                let same = extract_money_tokens(line);
                if let Some(&v) = same.first() {
                    return v.abs();
                }
                for next in lines.iter().skip(i + 1).take(2) {
                    let trimmed = next.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if NEXT_BOX_RE.is_match(trimmed) {
                        break;
                    }
                    let nums = extract_money_tokens(trimmed);
                    if let Some(&v) = nums.first() {
                        return v.abs();
                    }
                }
            }
        }
        0
    };
    let box16 = extract_single_box(r"(?i)\b16\s+state\s+wages");
    let box17 = extract_single_box(r"(?i)\b17\s+state\s+income\s+tax");

    // Scope Box 12 code extraction strictly between "12a" and "Employee's first name" / "15 State"
    // so middle initials (e.g. "SAMUEL D HERTS") never falsely trigger Box 12 Code D!
    let box12_start = lines
        .iter()
        .position(|l| l.to_lowercase().contains("12a"))
        .unwrap_or(0);
    let box12_end = lines
        .iter()
        .enumerate()
        .skip(box12_start)
        .find_map(|(idx, l)| {
            let ll = l.to_lowercase();
            if ll.contains("employee's first name") || ll.contains("15 state") {
                Some(idx)
            } else {
                None
            }
        })
        .unwrap_or(lines.len());
    let box12_region = lines[box12_start..box12_end].join("\n");

    let box12_code = |code: &str| -> i64 {
        let re = cached_regex(&format!(
            r"(?im)(?:^|\s)\b{code}\b\s+\$?((?:\d{{1,3}}(?:,\d{{3}})+|\d+)\.\d{{2}})"
        ))
        .unwrap();
        re.captures(&box12_region)
            .and_then(|c| parse_money_cents(&c[1]))
            .map(|v| v.abs())
            .unwrap_or(0)
    };

    let b12_d = box12_code("D");
    let b12_aa = box12_code("AA");
    let b12_w = box12_code("W");
    let b12_dd = box12_code("DD");

    // Extract Employer Name from line(s) below "c Employer's name" (splitting 4-up repeated columns)
    let mut employer = String::new();
    for (i, line) in lines.iter().enumerate() {
        if line.to_lowercase().contains("employer's name") {
            for next in lines.iter().skip(i + 1).take(3) {
                let trimmed = next.trim();
                if !trimmed.is_empty() {
                    employer = SPLIT_COL_RE
                        .split(trimmed)
                        .next()
                        .unwrap_or(trimmed)
                        .trim()
                        .to_string();
                    break;
                }
            }
            if !employer.is_empty() {
                break;
            }
        }
    }
    if employer.is_empty() {
        employer = detect_institution(text).unwrap_or_else(|| "Employer".to_string());
    }

    // Extract Employee Name from line(s) below "e Employee's first name"
    let mut employee_name = String::new();
    for (i, line) in lines.iter().enumerate() {
        if line.to_lowercase().contains("employee's first name") {
            for next in lines.iter().skip(i + 1).take(3) {
                let trimmed = next.trim();
                if !trimmed.is_empty() {
                    employee_name = SPLIT_COL_RE
                        .split(trimmed)
                        .next()
                        .unwrap_or(trimmed)
                        .trim()
                        .to_string();
                    break;
                }
            }
            if !employee_name.is_empty() {
                break;
            }
        }
    }

    let mut warnings = Vec::new();
    if box1 == 0 && box2 == 0 {
        warnings.push(
            "Some W-2 boxes use multi-column layouts—verify Box 1–17 values in the review form."
                .to_string(),
        );
    }

    ParsedDocument {
        document_kind: "w2".to_string(),
        parser_used: "Deterministic Form W-2 Parser (100% Local)".to_string(),
        detected_institution: Some(employer.clone()),
        detected_account_last_four: None,
        suggested_account_name: None,
        suggested_account_type: None,
        statement_date: Some(format!("{tax_year}-12-31")),
        ending_balance_cents: None,
        transactions: Vec::new(),
        paystub: None,
        bill: None,
        mortgage: None,
        w2: Some(StagedW2 {
            tax_year,
            employer,
            employee_name,
            box1_wages_cents: box1,
            box2_fed_tax_cents: box2,
            box3_ss_wages_cents: box3,
            box4_ss_tax_cents: box4,
            box5_medicare_wages_cents: box5,
            box6_medicare_tax_cents: box6,
            box12_401k_trad_cents: b12_d,
            box12_401k_roth_cents: b12_aa,
            box12_hsa_cents: b12_w,
            box12_health_cents: b12_dd,
            box16_state_wages_cents: box16,
            box17_state_tax_cents: box17,
            state_code: String::new(),
        }),
        tax_return: None,
        investment_statement: None,
        csv_headers: None,
        csv_sample_rows: None,
        warnings,
    }
}

/// Slice `pdftotext -layout` output strictly to Form 1040 Pages 1–2 so attached schedules
/// (Schedule 1/2/3/8812, Form 8889 HSA, worksheets) cannot collide with Form 1040 line numbers.
fn extract_form_1040_pages(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut seen_page2 = false;
    for line in text.lines() {
        let lower = line.to_lowercase();
        if seen_page2 && (lower.contains("attach to form 1040") || SCHED_START_RE.is_match(line)) {
            break;
        }
        if lower.contains("this is your total tax")
            || lower.contains("these are your total payments")
            || lower.contains("amount you owe")
            || lower.contains("sign here")
            || (lower.contains("form 1040") && lower.contains("page 2"))
        {
            seen_page2 = true;
        }
        out.push(line);
        if seen_page2 && lower.contains("www.irs.gov/form1040") {
            break;
        }
    }
    if out.is_empty() {
        text.lines().collect()
    } else {
        out
    }
}

/// Extract a dollar amount (in cents) from a Form 1040 summary line.
/// Handles:
/// - Official IRS layout with dot leaders, repeated line code (`9`, `11a`, `12e`, `37`), and optional trailing decimal dot (`190,558.`)
/// - Blank IRS boxes (`... This is the amount you overpaid . . 34`) without misreading the line number as dollars
/// - Two-line wrapped lines such as Line 37 ("This is the amount you owe." / "... 37  1,699.")
/// - Simplified/software text layouts without repeated line codes (`This is your total income   148,200`)
fn extract_1040_line(
    lines: &[&str],
    line_codes: &[&str],
    label_pats: &[&str],
    allow_next_line: bool,
) -> i64 {
    let codes_alt = line_codes.join("|");
    let code_and_val_re = cached_regex(&format!(
        r"(?i)(?:^|[\s.])(?:{codes_alt})\s+\$?((?:\d{{1,3}}(?:,\d{{3}})+|\d+)(?:\.(?:\d{{2}})?)?)\s*$"
    ));
    let blank_code_re = cached_regex(&format!(r"(?i)(?:^|[\s.])(?:{codes_alt})\s*$"));

    for pat in label_pats {
        let Some(label_re) = cached_regex(&format!("(?i){pat}")) else {
            continue;
        };
        for (idx, line) in lines.iter().enumerate() {
            let Some(m) = label_re.find(line) else {
                continue;
            };
            let tail = &line[m.end()..];

            if let Some(re) = &code_and_val_re
                && let Some(cap) = re.captures(tail)
                && let Some(val) = parse_money_cents(&cap[1])
            {
                return val.abs();
            }

            let is_blank_box = blank_code_re.as_ref().is_some_and(|re| re.is_match(tail));
            if !is_blank_box
                && let Some(cap) = PLAIN_VAL_1040_RE.captures(tail)
                && let Some(val) = parse_money_cents(&cap[1])
            {
                return val.abs();
            }

            if allow_next_line
                && let Some(next_line) = lines.get(idx + 1)
                && let Some(re) = &code_and_val_re
                && let Some(cap) = re.captures(next_line)
                && let Some(val) = parse_money_cents(&cap[1])
            {
                return val.abs();
            }
        }
    }
    0
}

/// Deterministic parser for IRS Form 1040 U.S. Individual Income Tax Return.
pub fn parse_tax_return_text(text: &str, filename: &str) -> ParsedDocument {
    let form_lines = extract_form_1040_pages(text);
    let form_text = form_lines.join("\n");

    // Prefer explicit IRS Form 1040 tax year header over export timestamps in filenames
    let tax_year = HEADER_YEAR_1040_RE
        .captures(&form_text)
        .and_then(|cap| cap[1].parse::<i32>().ok())
        .or_else(|| {
            FILENAME_YEAR_1040_RE
                .captures(filename)
                .and_then(|cap| cap[1].parse::<i32>().ok())
        })
        .or_else(|| detect_year_from_text(&format!("{form_text}\n{filename}")))
        .unwrap_or_else(|| Utc::now().year() - 1) as i64;

    // Detect explicitly checked Filing Status box on Form 1040 Page 1
    let checked_status = |label_pat: &str| -> bool {
        cached_regex(&format!(
            r"(?im)(?:^|\s)(?:\[x\]|x|☒|☑|✓)\s+{label_pat}"
        ))
        .is_some_and(|re| re.is_match(&form_text))
    };
    let explicit_status = |label_pat: &str| -> bool {
        cached_regex(&format!(r"(?im)filing\s+status\s*[:\-]\s*{label_pat}"))
            .is_some_and(|re| re.is_match(&form_text))
    };
    let filing_status = if checked_status(r"married\s+filing\s+jointly")
        || checked_status(r"qualifying\s+(?:surviving\s+spouse|widow)")
        || explicit_status(r"married\s+filing\s+jointly")
    {
        "married_filing_jointly"
    } else if checked_status(r"married\s+filing\s+separately")
        || explicit_status(r"married\s+filing\s+separately")
    {
        "married_filing_separately"
    } else if checked_status(r"head\s+of\s+household")
        || explicit_status(r"head\s+of\s+household")
    {
        "head_of_household"
    } else {
        "single"
    }
    .to_string();

    let total_income = extract_1040_line(
        &form_lines,
        &["9"],
        &[r"this\s+is\s+your\s+total\s+income", r"\b9\b.*total\s+income"],
        true,
    );
    let agi = extract_1040_line(
        &form_lines,
        &["11a", "11b", "11"],
        &[
            r"this\s+is\s+your\s+adjusted\s+gross\s+income",
            r"amount\s+from\s+line\s+11a\s*\(adjusted\s+gross\s+income\)",
            r"\b11[ab]?\b.*adjusted\s+gross\s+income",
        ],
        true,
    );
    let deduction = extract_1040_line(
        &form_lines,
        &["12e", "12"],
        &[
            r"standard\s+deduction\s+or\s+itemized\s+deductions",
            r"\b12e?\b.*standard\s+deduction",
        ],
        true,
    );
    let taxable_income = extract_1040_line(
        &form_lines,
        &["15"],
        &[
            r"this\s+is\s+your\s+taxable\s+income",
            r"\b15\b.*taxable\s+income",
        ],
        true,
    );
    let total_tax = extract_1040_line(
        &form_lines,
        &["24"],
        &[r"this\s+is\s+your\s+total\s+tax", r"\b24\b.*total\s+tax"],
        true,
    );
    let total_payments = extract_1040_line(
        &form_lines,
        &["33"],
        &[
            r"these\s+are\s+your\s+total\s+payments",
            r"\b33\b.*total\s+payments",
        ],
        true,
    );
    let refund = extract_1040_line(
        &form_lines,
        &["35a", "34"],
        &[
            r"amount\s+you\s+overpaid",
            r"want\s+refunded\s+to\s+you",
            r"\b35a\b.*refunded",
        ],
        false,
    );
    let owed = extract_1040_line(
        &form_lines,
        &["37"],
        &[
            r"this\s+is\s+the\s+amount\s+you\s+owe",
            r"amount\s+you\s+owe",
            r"www\.irs\.gov/payments",
        ],
        true,
    );

    // Every Form 1040 line 12 mentions "(from Schedule A)"; only mark itemized if Schedule A is actually attached
    let has_schedule_a = SCHED_A_RE.is_match(text) || ITEMIZED_LABEL_RE.is_match(text);
    let deduction_type = if has_schedule_a {
        "itemized"
    } else {
        "standard"
    }
    .to_string();

    let mut warnings = Vec::new();
    if agi == 0 && total_tax == 0 {
        warnings.push(
            "Verify Form 1040 summary lines (9, 11/11a, 12/12e, 15, 24, 33, 34/37) against the PDF preview before committing."
                .to_string(),
        );
    }

    ParsedDocument {
        document_kind: "tax_return".to_string(),
        parser_used: "Deterministic Form 1040 Parser (100% Local)".to_string(),
        detected_institution: Some("IRS Form 1040".to_string()),
        detected_account_last_four: None,
        suggested_account_name: None,
        suggested_account_type: None,
        statement_date: Some(format!("{tax_year}-12-31")),
        ending_balance_cents: None,
        transactions: Vec::new(),
        paystub: None,
        bill: None,
        mortgage: None,
        w2: None,
        tax_return: Some(StagedTaxReturn {
            tax_year,
            filing_status,
            total_income_cents: total_income,
            agi_cents: agi,
            deduction_type,
            deduction_cents: deduction,
            taxable_income_cents: taxable_income,
            total_tax_cents: total_tax,
            total_payments_cents: total_payments,
            refund_cents: refund,
            amount_owed_cents: owed,
            state_tax_cents: 0,
        }),
        investment_statement: None,
        csv_headers: None,
        csv_sample_rows: None,
        warnings,
    }
}
