use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::db::models::ParserProfile;
use crate::parsers::{
    compute_tx_dedup_hash, parse_date_flexible, parse_money_cents, ParsedDocument,
    StagedTransaction,
};
use crate::rules::normalize_merchant_name;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvProfileConfig {
    pub date_column: String,
    #[serde(default)]
    pub post_date_column: Option<String>,
    pub description_column: String,
    #[serde(default)]
    pub merchant_column: Option<String>,
    #[serde(default)]
    pub amount_column: Option<String>,
    #[serde(default)]
    pub debit_column: Option<String>,
    #[serde(default)]
    pub credit_column: Option<String>,
    #[serde(default)]
    pub balance_column: Option<String>,
    #[serde(default)]
    pub category_column: Option<String>,
    /// When true, positive amounts in the CSV are expenses (e.g., Amex, Discover, Apple Card).
    #[serde(default)]
    pub invert_sign: bool,
    #[serde(default)]
    pub skip_rows: usize,
}

struct BuiltinCsvPreset {
    name: &'static str,
    institution: &'static str,
    required_headers: &'static [&'static str],
    config: CsvProfileConfig,
}

fn builtin_presets() -> Vec<BuiltinCsvPreset> {
    vec![
        BuiltinCsvPreset {
            name: "Chase Credit / Checking CSV",
            institution: "Chase",
            required_headers: &["transaction date", "description", "amount"],
            config: CsvProfileConfig {
                date_column: "Transaction Date".into(),
                post_date_column: Some("Post Date".into()),
                description_column: "Description".into(),
                merchant_column: None,
                amount_column: Some("Amount".into()),
                debit_column: None,
                credit_column: None,
                balance_column: Some("Balance".into()),
                category_column: Some("Category".into()),
                invert_sign: false,
                skip_rows: 0,
            },
        },
        BuiltinCsvPreset {
            name: "Capital One CSV",
            institution: "Capital One",
            required_headers: &["transaction date", "description", "debit", "credit"],
            config: CsvProfileConfig {
                date_column: "Transaction Date".into(),
                post_date_column: Some("Posted Date".into()),
                description_column: "Description".into(),
                merchant_column: None,
                amount_column: None,
                debit_column: Some("Debit".into()),
                credit_column: Some("Credit".into()),
                balance_column: None,
                category_column: Some("Category".into()),
                invert_sign: false,
                skip_rows: 0,
            },
        },
        BuiltinCsvPreset {
            name: "Apple Card CSV",
            institution: "Apple Card",
            required_headers: &["transaction date", "merchant", "amount (usd)"],
            config: CsvProfileConfig {
                date_column: "Transaction Date".into(),
                post_date_column: Some("Clearing Date".into()),
                description_column: "Description".into(),
                merchant_column: Some("Merchant".into()),
                amount_column: Some("Amount (USD)".into()),
                debit_column: None,
                credit_column: None,
                balance_column: None,
                category_column: Some("Category".into()),
                invert_sign: true,
                skip_rows: 0,
            },
        },
        BuiltinCsvPreset {
            name: "Discover CSV",
            institution: "Discover",
            required_headers: &["trans. date", "description", "amount"],
            config: CsvProfileConfig {
                date_column: "Trans. Date".into(),
                post_date_column: Some("Post Date".into()),
                description_column: "Description".into(),
                merchant_column: None,
                amount_column: Some("Amount".into()),
                debit_column: None,
                credit_column: None,
                balance_column: None,
                category_column: Some("Category".into()),
                invert_sign: true,
                skip_rows: 0,
            },
        },
        BuiltinCsvPreset {
            name: "Citi CSV",
            institution: "Citi",
            required_headers: &["date", "description", "debit", "credit"],
            config: CsvProfileConfig {
                date_column: "Date".into(),
                post_date_column: None,
                description_column: "Description".into(),
                merchant_column: None,
                amount_column: None,
                debit_column: Some("Debit".into()),
                credit_column: Some("Credit".into()),
                balance_column: None,
                category_column: None,
                invert_sign: false,
                skip_rows: 0,
            },
        },
        BuiltinCsvPreset {
            name: "Bank of America CSV",
            institution: "Bank of America",
            required_headers: &["date", "description", "amount", "running bal."],
            config: CsvProfileConfig {
                date_column: "Date".into(),
                post_date_column: None,
                description_column: "Description".into(),
                merchant_column: None,
                amount_column: Some("Amount".into()),
                debit_column: None,
                credit_column: None,
                balance_column: Some("Running Bal.".into()),
                category_column: None,
                invert_sign: false,
                skip_rows: 0,
            },
        },
        BuiltinCsvPreset {
            name: "American Express CSV",
            institution: "American Express",
            required_headers: &["date", "description", "card member", "amount"],
            config: CsvProfileConfig {
                date_column: "Date".into(),
                post_date_column: None,
                description_column: "Description".into(),
                merchant_column: None,
                amount_column: Some("Amount".into()),
                debit_column: None,
                credit_column: None,
                balance_column: None,
                category_column: Some("Category".into()),
                invert_sign: true,
                skip_rows: 0,
            },
        },
    ]
}

fn find_header_index(headers: &[String], wanted: &str) -> Option<usize> {
    let w = wanted.trim().to_lowercase();
    headers.iter().position(|h| h.trim().to_lowercase() == w)
}

fn detect_generic_config(headers: &[String]) -> Option<CsvProfileConfig> {
    let lower: Vec<String> = headers.iter().map(|h| h.trim().to_lowercase()).collect();

    let pick = |candidates: &[&str]| -> Option<String> {
        for cand in candidates {
            if let Some(idx) = lower.iter().position(|h| h == cand || h.contains(cand)) {
                return Some(headers[idx].clone());
            }
        }
        None
    };

    let date_col = pick(&[
        "transaction date",
        "trans. date",
        "posting date",
        "posted date",
        "date",
    ])?;
    let desc_col = pick(&[
        "description",
        "merchant",
        "payee",
        "name",
        "memo",
        "details",
    ])?;

    let post_col = pick(&["post date", "posted date", "clearing date"])
        .filter(|c| c != &date_col);
    let merchant_col = pick(&["merchant", "payee"]).filter(|c| c != &desc_col);
    let amount_col = pick(&["amount", "amount (usd)", "value", "total"]);
    let debit_col = pick(&["debit", "withdrawal", "charge", "outflow"]);
    let credit_col = pick(&["credit", "deposit", "payment", "inflow"]);
    let balance_col = pick(&["running bal", "balance", "ending balance"]);
    let category_col = pick(&["category"]);

    if amount_col.is_none() && debit_col.is_none() && credit_col.is_none() {
        return None;
    }

    Some(CsvProfileConfig {
        date_column: date_col,
        post_date_column: post_col,
        description_column: desc_col,
        merchant_column: merchant_col,
        amount_column: amount_col,
        debit_column: debit_col,
        credit_column: credit_col,
        balance_column: balance_col,
        category_column: category_col,
        invert_sign: false,
        skip_rows: 0,
    })
}

pub fn parse_csv(
    content: &str,
    custom_profiles: &[ParserProfile],
    explicit_config: Option<(&str, CsvProfileConfig)>,
) -> ParsedDocument {
    let mut doc = ParsedDocument {
        document_kind: "statement".to_string(),
        ..Default::default()
    };

    // Strip UTF-8 BOM if present
    let content = content.trim_start_matches('\u{feff}');
    let skip_rows = explicit_config.as_ref().map(|(_, c)| c.skip_rows).unwrap_or(0);
    let sliced: String = content.lines().skip(skip_rows).collect::<Vec<_>>().join("\n");

    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(sliced.as_bytes());

    let headers: Vec<String> = match rdr.headers() {
        Ok(h) => h.iter().map(|s| s.trim().to_string()).collect(),
        Err(err) => {
            doc.warnings.push(format!("Failed to read CSV headers: {err}"));
            return doc;
        }
    };

    let all_rows: Vec<Vec<String>> = rdr
        .records()
        .filter_map(Result::ok)
        .map(|rec| rec.iter().map(|s| s.trim().to_string()).collect())
        .filter(|row: &Vec<String>| row.iter().any(|cell| !cell.is_empty()))
        .collect();

    doc.csv_headers = Some(headers.clone());
    doc.csv_sample_rows = Some(all_rows.iter().take(5).cloned().collect());

    let headers_lower: Vec<String> = headers.iter().map(|h| h.to_lowercase()).collect();

    // 1. Resolve which CSV profile config to apply
    let (parser_name, institution, cfg) = if let Some((name, cfg)) = explicit_config {
        (name.to_string(), None, cfg)
    } else {
        // Try saved custom CSV profiles first
        let mut matched_custom = None;
        for profile in custom_profiles.iter().filter(|p| p.format == "csv") {
            if let Ok(cfg) = serde_json::from_str::<CsvProfileConfig>(&profile.config_json) {
                let has_date = find_header_index(&headers, &cfg.date_column).is_some();
                let has_desc = find_header_index(&headers, &cfg.description_column).is_some();
                let has_amt = cfg
                    .amount_column
                    .as_deref()
                    .and_then(|c| find_header_index(&headers, c))
                    .is_some()
                    || cfg
                        .debit_column
                        .as_deref()
                        .and_then(|c| find_header_index(&headers, c))
                        .is_some();
                if has_date && has_desc && has_amt {
                    matched_custom = Some((
                        format!("Custom CSV: {}", profile.name),
                        (!profile.institution.is_empty()).then(|| profile.institution.clone()),
                        cfg,
                    ));
                    break;
                }
            }
        }

        if let Some(m) = matched_custom {
            m
        } else if let Some(preset) = builtin_presets().into_iter().find(|p| {
            p.required_headers
                .iter()
                .all(|req| headers_lower.iter().any(|h| h == req))
        }) {
            (
                preset.name.to_string(),
                Some(preset.institution.to_string()),
                preset.config,
            )
        } else if let Some(generic) = detect_generic_config(&headers) {
            ("Generic CSV Auto-Detector".to_string(), None, generic)
        } else {
            doc.warnings.push(
                "Could not auto-detect CSV columns. Map columns below and save a reusable profile."
                    .to_string(),
            );
            return doc;
        }
    };

    doc.parser_used = parser_name;
    doc.detected_institution = institution;

    let date_idx = find_header_index(&headers, &cfg.date_column);
    let post_idx = cfg
        .post_date_column
        .as_deref()
        .and_then(|c| find_header_index(&headers, c));
    let desc_idx = find_header_index(&headers, &cfg.description_column);
    let merchant_idx = cfg
        .merchant_column
        .as_deref()
        .and_then(|c| find_header_index(&headers, c));
    let amt_idx = cfg
        .amount_column
        .as_deref()
        .and_then(|c| find_header_index(&headers, c));
    let debit_idx = cfg
        .debit_column
        .as_deref()
        .and_then(|c| find_header_index(&headers, c));
    let credit_idx = cfg
        .credit_column
        .as_deref()
        .and_then(|c| find_header_index(&headers, c));
    let bal_idx = cfg
        .balance_column
        .as_deref()
        .and_then(|c| find_header_index(&headers, c));

    let (Some(date_idx), Some(desc_idx)) = (date_idx, desc_idx) else {
        doc.warnings.push("Selected CSV profile columns do not match this file's headers.".to_string());
        return doc;
    };

    let mut seen_counts: HashMap<(String, i64, String), usize> = HashMap::new();
    let mut latest_date: Option<String> = None;
    let mut latest_balance: Option<(String, i64)> = None;

    for (row_num, row) in all_rows.iter().enumerate() {
        let raw_date = row.get(date_idx).map(String::as_str).unwrap_or("");
        let Some(tx_date) = parse_date_flexible(raw_date, None) else {
            continue;
        };

        let raw_desc = row.get(desc_idx).map(String::as_str).unwrap_or("").trim();
        if raw_desc.is_empty() {
            continue;
        }

        let amount_cents = if let Some(idx) = amt_idx {
            let Some(mut amt) = row.get(idx).and_then(|s| parse_money_cents(s)) else {
                doc.warnings.push(format!("Skipped row {}: invalid amount", row_num + 2));
                continue;
            };
            if cfg.invert_sign {
                amt = -amt;
            }
            amt
        } else {
            let debit = debit_idx
                .and_then(|i| row.get(i))
                .and_then(|s| parse_money_cents(s))
                .map(|v| v.abs())
                .unwrap_or(0);
            let credit = credit_idx
                .and_then(|i| row.get(i))
                .and_then(|s| parse_money_cents(s))
                .map(|v| v.abs())
                .unwrap_or(0);
            if debit == 0 && credit == 0 {
                continue;
            }
            credit - debit
        };

        let post_date = post_idx
            .and_then(|i| row.get(i))
            .and_then(|s| parse_date_flexible(s, None));

        let merchant_raw = merchant_idx
            .and_then(|i| row.get(i))
            .filter(|s| !s.trim().is_empty())
            .map(String::as_str)
            .unwrap_or(raw_desc);

        if let Some(b_idx) = bal_idx
            && let Some(bal) = row.get(b_idx).and_then(|s| parse_money_cents(s))
            && latest_balance
                .as_ref()
                .is_none_or(|(d, _)| tx_date >= *d)
        {
            latest_balance = Some((tx_date.clone(), bal));
        }

        if latest_date.as_ref().is_none_or(|d| tx_date > *d) {
            latest_date = Some(tx_date.clone());
        }

        let key = (tx_date.clone(), amount_cents, raw_desc.to_lowercase());
        let occ = *seen_counts.entry(key).and_modify(|c| *c += 1).or_insert(0);
        let dedup_hash = compute_tx_dedup_hash(&tx_date, amount_cents, raw_desc, occ);

        doc.transactions.push(StagedTransaction {
            tx_date,
            post_date,
            merchant: normalize_merchant_name(merchant_raw),
            raw_description: raw_desc.to_string(),
            amount_cents,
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

    doc.statement_date = latest_date;
    if let Some((_, bal)) = latest_balance {
        doc.ending_balance_cents = Some(bal);
    }

    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chase_csv_detection_and_parsing() {
        let sample = "\
Transaction Date,Post Date,Description,Category,Type,Amount,Memo
11/02/2026,11/03/2026,TRADER JOE'S #123,Groceries,Sale,-84.52,
11/05/2026,11/06/2026,PAYMENT THANK YOU - WEB,,Payment,1250.00,
";
        let doc = parse_csv(sample, &[], None);
        assert_eq!(doc.detected_institution.as_deref(), Some("Chase"));
        assert_eq!(doc.transactions.len(), 2);
        assert_eq!(doc.transactions[0].tx_date, "2026-11-02");
        assert_eq!(doc.transactions[0].amount_cents, -8_452);
        assert_eq!(doc.transactions[1].amount_cents, 125_000);
    }

    #[test]
    fn test_capital_one_debit_credit_csv() {
        let sample = "\
Transaction Date,Posted Date,Card No.,Description,Category,Debit,Credit
2026-11-01,2026-11-02,4321,CHIPOTLE 0451,Dining,16.45,
2026-11-04,2026-11-04,4321,CAPITAL ONE AUTOPAY PYMT,Payment/Credit,,500.00
";
        let doc = parse_csv(sample, &[], None);
        assert_eq!(doc.detected_institution.as_deref(), Some("Capital One"));
        assert_eq!(doc.transactions.len(), 2);
        assert_eq!(doc.transactions[0].amount_cents, -1_645);
        assert_eq!(doc.transactions[1].amount_cents, 50_000);
    }
}
