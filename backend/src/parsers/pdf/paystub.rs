use std::sync::LazyLock;

use chrono::Utc;
use regex::Regex;

use crate::parsers::pdf::{
    detect_account_last_four, detect_year_from_text, extract_money_tokens, first_date_after_label,
    first_money_after_label,
};
use crate::parsers::{parse_date_flexible, ParsedDocument, PaystubLineItem, StagedPaystub};

static DATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{1,2}/\d{1,2}/\d{2,4})\b").unwrap());
static ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z][A-Za-z0-9\s\.\-&()/]+?)\s{2,}(.+)$").unwrap());
static EMPLOYER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^(?:employer|company(?:\s+name)?)\s*[:\-]\s*(.+)$").unwrap());

pub(super) fn parse_ornl_two_column_paystub(text: &str, filename: &str) -> ParsedDocument {
    let lines: Vec<&str> = text.lines().collect();
    let mut pay_date: Option<String> = None;
    let mut period_start: Option<String> = None;
    let mut period_end: Option<String> = None;


    for (i, line) in lines.iter().enumerate() {
        let up = line.to_uppercase();
        if up.contains("DATE PAID") && i + 1 < lines.len() {
            let dates: Vec<String> = DATE_RE
                .captures_iter(lines[i + 1])
                .filter_map(|c| parse_date_flexible(&c[1], None))
                .collect();
            if let Some(d) = dates.first() {
                pay_date = Some(d.clone());
            }
            if dates.len() >= 2 {
                period_start = Some(dates[dates.len() - 1].clone());
            }
        }
        if up.contains("PERIOD ENDING") {
            // Period end date appears on one of the next 1..=3 lines at the right edge
            for next in lines.iter().skip(i + 1).take(3) {
                if let Some(cap) = DATE_RE.captures(next)
                    && let Some(d) = parse_date_flexible(&cap[1], None)
                {
                    period_end = Some(d);
                    break;
                }
            }
        }
    }

    let pay_date = pay_date.unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());

    let lower = text.to_lowercase();
    let employer = if lower.contains("oak ridge, tn") || lower.contains("post office box 2008") {
        "UT-Battelle (ORNL)".to_string()
    } else if lower.contains("ut-battelle") {
        "UT-Battelle".to_string()
    } else {
        filename.to_string()
    };

    // Find column start of DEDUCTIONS header to cleanly split left (Earnings) vs right (Deductions)
    let ded_col = lines
        .iter()
        .find_map(|l| l.find("DEDUCTIONS"))
        .map(|pos| pos.saturating_sub(8));

    let mut gross = 0i64;
    let mut net = 0i64;
    let mut fed = 0i64;
    let mut state = 0i64;
    let mut fica = 0i64;
    let mut medicare = 0i64;
    let mut k401 = 0i64;
    let mut hsa = 0i64;
    let mut health = 0i64;
    let mut other_pretax = 0i64;
    let mut post_tax = 0i64;
    let mut employer_match = 0i64;
    let mut line_items = Vec::new();


    let header_idx = lines
        .iter()
        .position(|l| l.contains("EARNINGS") && l.contains("DEDUCTIONS"))
        .unwrap_or(0);

    for line in lines.iter().skip(header_idx + 1) {
        let trimmed_all = line.trim();
        if trimmed_all.is_empty()
            || trimmed_all.starts_with("IRS TAXABLE")
            || trimmed_all.starts_with("STATEMENT OF EARNINGS")
            || trimmed_all.starts_with("IMPORTANT NOTES")
        {
            if trimmed_all.starts_with("IRS TAXABLE") || trimmed_all.starts_with("STATEMENT OF EARNINGS") {
                break;
            }
            continue;
        }

        let (left_part, right_part) = if let Some(split_at) = ded_col {
            if line.len() > split_at {
                (&line[..split_at], &line[split_at..])
            } else {
                (*line, "")
            }
        } else {
            (*line, "")
        };

        // Parse Left Side (Earnings: Label | Hours | Current | YTD)
        if let Some(cap) = ITEM_RE.captures(left_part) {
            let label = cap[1].trim();
            let nums = extract_money_tokens(&cap[2]);
            // Earnings table has [hours, current, ytd] -> current is index 1 (or 0 if only 2 cols)
            let current = if nums.len() >= 3 {
                nums[1].abs()
            } else if !nums.is_empty() {
                nums[0].abs()
            } else {
                0
            };

            let ll = label.to_lowercase();
            if ll.contains("total gross") {
                gross = current;
            } else if ll.contains("healthsavingser") && current > 0 {
                employer_match += current;
                line_items.push(PaystubLineItem {
                    label: label.to_string(),
                    group: "employer".to_string(),
                    amount_cents: current,
                });
            } else if current > 0 {
                line_items.push(PaystubLineItem {
                    label: label.to_string(),
                    group: "earnings".to_string(),
                    amount_cents: current,
                });
            }
        }

        // Parse Right Side (Deductions: Label | Current | YTD)
        if let Some(cap) = ITEM_RE.captures(right_part) {
            let label = cap[1].trim();
            let nums = extract_money_tokens(&cap[2]);
            let Some(&raw_current) = nums.first() else {
                continue;
            };
            let current = raw_current.abs();
            let ll = label.to_lowercase();

            if ll == "net pay" || ll.starts_with("net pay") {
                net = current;
                continue;
            }
            if ll.contains("healthsavingser") {
                // Already handled as employer contribution (not employee deduction)
                continue;
            }

            let group = if ll.contains("fed withholding") || ll.contains("federal") {
                fed += current;
                "taxes"
            } else if ll.contains("state") && ll.contains("tax") {
                state += current;
                "taxes"
            } else if ll.contains("social sec") || ll.contains("oasdi") || ll.contains("fica") {
                fica += current;
                "taxes"
            } else if ll.contains("medicare") {
                medicare += current;
                "taxes"
            } else if ll.contains("roth savings")
                || ll.contains("savings pl")
                || ll.contains("401")
                || ll.contains("thrift")
            {
                k401 += current;
                "pretax"
            } else if ll.contains("healthsavings") || ll.contains("hsa") {
                hsa += current;
                "pretax"
            } else if ll.contains("pretaxcc")
                || ll.contains("pretx delta")
                || ll.contains("medical")
                || ll.contains("dental")
                || ll.contains("vision")
                || ll.contains("health")
            {
                health += current;
                "pretax"
            } else if ll.contains("pension") || ll.starts_with("pretax") || ll.starts_with("pretx")
            {
                other_pretax += current;
                "pretax"
            } else {
                post_tax += current;
                "posttax"
            };

            if current > 0 {
                line_items.push(PaystubLineItem {
                    label: label.to_string(),
                    group: group.to_string(),
                    amount_cents: current,
                });
            }
        }
    }

    let mut warnings = Vec::new();
    if gross == 0 && net == 0 {
        warnings.push("Could not detect Gross/Net Pay; verify values in the review form.".to_string());
    }

    ParsedDocument {
        document_kind: "paystub".to_string(),
        parser_used: "UT-Battelle / ORNL Paystub Parser".to_string(),
        detected_institution: Some(employer.clone()),
        detected_account_last_four: None,
        suggested_account_name: None,
        suggested_account_type: None,
        statement_date: Some(pay_date.clone()),
        ending_balance_cents: None,
        transactions: Vec::new(),
        paystub: Some(StagedPaystub {
            pay_date,
            period_start,
            period_end,
            employer,
            gross_pay_cents: gross,
            net_pay_cents: net,
            federal_tax_cents: fed,
            state_tax_cents: state,
            fica_tax_cents: fica,
            medicare_tax_cents: medicare,
            retirement_401k_cents: k401,
            hsa_cents: hsa,
            health_insurance_cents: health,
            other_pretax_cents: other_pretax,
            post_tax_deductions_cents: post_tax,
            employer_match_cents: employer_match,
            line_items,
        }),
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

pub fn parse_paystub_text(text: &str, filename: &str) -> ParsedDocument {
    let year = detect_year_from_text(text);
    let pay_date = first_date_after_label(
        text,
        &["pay date", "check date", "payment date", "date paid"],
        year,
    )
    .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());

    let period_start = first_date_after_label(
        text,
        &["period begin", "period start", "pay period start", "pay period"],
        year,
    );
    let period_end = first_date_after_label(
        text,
        &["period end", "pay period end", "through", "to"],
        year,
    );

    let employer = EMPLOYER_RE
        .captures(text)
        .map(|c| c[1].trim().to_string())
        .or_else(|| {
            text.lines()
                .map(str::trim)
                .find(|line| {
                    let ll = line.to_lowercase();
                    line.len() >= 3
                        && line.len() <= 60
                        && !ll.contains("earnings statement")
                        && !ll.contains("pay stub")
                        && !ll.contains("pay statement")
                        && !ll.contains("post office box")
                        && !ll.contains("p.o. box")
                        && !ll.contains("confidential")
                })
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| filename.to_string());

    let gross = first_money_after_label(
        text,
        &["gross pay", "total gross", "gross earnings", "current gross"],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let net = first_money_after_label(
        text,
        &["net pay", "take home", "total net", "net check", "direct deposit"],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let fed = first_money_after_label(
        text,
        &[
            "federal income tax",
            "federal withholding",
            "fed withholding",
            "federal tax",
            "fed income tax",
            "fitw",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let state = first_money_after_label(
        text,
        &["state income tax", "state withholding", "state tax", "sitw"],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let fica = first_money_after_label(
        text,
        &["social security", "fed social secu", "oasdi", "fica"],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let medicare = first_money_after_label(text, &["medicare tax", "fed medicare", "medicare"])
        .map(|v| v.abs())
        .unwrap_or(0);
    let k401 = first_money_after_label(
        text,
        &[
            r"401\(k\)\s*(?:employee|pre-?tax|contrib|deferral)?",
            r"401k\s*(?:employee|pre-?tax)?",
            r"traditional\s*401",
            r"roth\s*401",
            r"roth\s*savings",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let hsa = first_money_after_label(
        text,
        &[
            r"hsa\s*(?:employee|pre-?tax|contrib)?",
            "health savings account",
            "healthsavings",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let health = first_money_after_label(
        text,
        &["medical", "health insurance", "dental", "vision"],
    )
    .map(|v| v.abs())
    .unwrap_or(0);
    let employer_match = first_money_after_label(
        text,
        &[
            r"employer\s*401\(k\)\s*match",
            r"401\(k\)\s*(?:er|employer)\s*match",
            "employer match",
            "company match",
        ],
    )
    .map(|v| v.abs())
    .unwrap_or(0);

    let mut line_items = Vec::new();
    for (label, group, amount) in [
        ("Gross Pay", "earnings", gross),
        ("Federal Income Tax", "taxes", fed),
        ("State Income Tax", "taxes", state),
        ("Social Security (FICA)", "taxes", fica),
        ("Medicare", "taxes", medicare),
        ("401(k) Contribution", "pretax", k401),
        ("HSA Contribution", "pretax", hsa),
        ("Health Insurance", "pretax", health),
        ("Employer 401(k) Match", "employer", employer_match),
    ] {
        if amount > 0 {
            line_items.push(PaystubLineItem {
                label: label.to_string(),
                group: group.to_string(),
                amount_cents: amount,
            });
        }
    }

    let mut warnings = Vec::new();
    if gross == 0 && net == 0 {
        warnings.push(
            "Could not automatically detect Gross/Net Pay. Verify values in the review form."
                .to_string(),
        );
    }

    ParsedDocument {
        document_kind: "paystub".to_string(),
        parser_used: "Deterministic Paystub Layout Parser".to_string(),
        detected_institution: Some(employer.clone()),
        detected_account_last_four: detect_account_last_four(text),
        suggested_account_name: None,
        suggested_account_type: None,
        statement_date: Some(pay_date.clone()),
        ending_balance_cents: None,
        transactions: Vec::new(),
        paystub: Some(StagedPaystub {
            pay_date,
            period_start,
            period_end,
            employer,
            gross_pay_cents: gross,
            net_pay_cents: net,
            federal_tax_cents: fed,
            state_tax_cents: state,
            fica_tax_cents: fica,
            medicare_tax_cents: medicare,
            retirement_401k_cents: k401,
            hsa_cents: hsa,
            health_insurance_cents: health,
            other_pretax_cents: 0,
            post_tax_deductions_cents: 0,
            employer_match_cents: employer_match,
            line_items,
        }),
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

