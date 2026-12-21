use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::db::{get_setting, set_setting};
use crate::db::models::RecurringBill;
use crate::error::{AppError, AppResult};
use crate::services::bill_patterns::BillVendorMatcher;

const DISMISSED_KEY: &str = "dismissed_bill_candidates";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillSampleTx {
    pub tx_date: String,
    pub merchant: String,
    pub amount_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredBillCandidate {
    pub fingerprint: String,
    pub suggested_name: String,
    pub vendor_pattern: String,
    pub vendor_match_type: String,
    pub expected_amount_cents: i64,
    pub offset_cents: i64,
    pub offset_pattern: String,
    pub offset_label: String,
    pub avg_amount_cents: i64,
    pub min_amount_cents: i64,
    pub max_amount_cents: i64,
    pub frequency: String,
    pub due_day: i64,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub account_id: Option<String>,
    pub account_name: Option<String>,
    pub occurrences: usize,
    pub distinct_months: usize,
    pub last_paid_date: String,
    pub next_expected_date: String,
    pub is_variable: bool,
    pub autopay_suggested: bool,
    pub confidence: f64,
    pub reason: String,
    pub sample_transactions: Vec<BillSampleTx>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoverBillsResponse {
    pub candidates: Vec<DiscoveredBillCandidate>,
    pub dismissed_count: usize,
}

#[derive(Debug, Clone)]
pub struct ExpenseTxRow {
    pub tx_date: String,
    pub merchant: String,
    pub raw_description: String,
    pub amount_cents: i64, // positive magnitude
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub account_id: Option<String>,
    pub account_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreditTxRow {
    pub tx_date: String,
    pub merchant: String,
    pub raw_description: String,
    pub amount_cents: i64, // positive credit magnitude
    pub account_id: Option<String>,
}

static PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:ach:|web\s+branch:|pos:|debit:|gglpay\s+|apf\*|sq\s*\*|tst\*|sp\s+|bt\*)")
        .unwrap()
});
static URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:https?://\S+|www\.\S+|\S+\.(?:com|net|org|io|co|gov)(?:/\S*)?)").unwrap()
});
static PHONE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b1?[-.\s]?\(?\d{3}\)?[-.\s]\d{3}[-.\s]?\d{4}\b").unwrap()
});
static MMYY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,2}/\d{2}\b").unwrap());
static MON_YR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|sept|oct|nov|dec)[a-z]*\s+20\d{2}\b",
    )
    .unwrap()
});
static HASH_NUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[#*]\d+").unwrap());
static LONG_NUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{4,}\b").unwrap());
static PUNCT_SEP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[*_,/\\#]+").unwrap());

const STOP_TOKENS: &[&str] = &[
    // US state abbreviations
    "al", "ak", "az", "ar", "ca", "co", "ct", "de", "fl", "ga", "hi", "id", "il", "in", "ia",
    "ks", "ky", "la", "me", "md", "ma", "mi", "mn", "ms", "mo", "mt", "ne", "nv", "nh", "nj",
    "nm", "ny", "nc", "nd", "oh", "ok", "or", "pa", "ri", "sc", "sd", "tn", "tx", "ut", "vt",
    "va", "wa", "wv", "wi", "wy", "dc",
    // Bank / statement noise tokens
    "cash", "autopay", "paymnt", "payment", "payments", "banno", "xfer", "ums", "bill", "e-comm",
    "ecomm", "online", "web", "ach", "dbt", "crd", "inc", "llc", "corp", "co", "ba", "da",
    // Common city words that vary across merchant strings
    "new", "york", "city", "san", "francisco", "oak", "ridge", "knoxville", "powell", "atlanta",
    "bentonville", "lenoir", "farragut", "mount", "juliet", "marietta", "chattanooga", "renton",
    "baltimore", "wilmington", "jacksonville", "weehawken", "dover",
];

/// Normalize a merchant string into a stable canonical grouping key that collapses
/// monthly rotating invoice codes (e.g. "Google *fi Nblc3v" & "Google *fi 4xdsj6" -> "google fi"),
/// month stamps ("Walmart+ Member 11/26" -> "walmart+ member"), and phone/URL changes.
pub fn canonical_bill_key(merchant: &str) -> String {
    let mut s = merchant.trim().to_lowercase();
    s = PREFIX_RE.replace(&s, "").to_string();
    s = URL_RE.replace_all(&s, " ").to_string();
    s = PHONE_RE.replace_all(&s, " ").to_string();
    s = MMYY_RE.replace_all(&s, " ").to_string();
    s = MON_YR_RE.replace_all(&s, " ").to_string();
    s = HASH_NUM_RE.replace_all(&s, " ").to_string();
    s = LONG_NUM_RE.replace_all(&s, " ").to_string();
    s = PUNCT_SEP_RE.replace_all(&s, " ").to_string();

    let mut tokens = Vec::new();
    for raw_tok in s.split_whitespace() {
        let tok = raw_tok.trim_matches(|c: char| matches!(c, '-' | '.' | ':' | '(' | ')' | '\''));
        if tok.is_empty() {
            continue;
        }
        let has_alpha = tok.chars().any(|c| c.is_ascii_alphabetic());
        let has_digit = tok.chars().any(|c| c.is_ascii_digit());
        // Skip rotating alphanumeric reference/invoice codes (e.g. "nblc3v", "4xdsj6", "g1sk003a")
        if tok.len() >= 5 && has_alpha && has_digit && tok != "401k" {
            continue;
        }
        // Skip bare 3-digit area codes left over from odd phone formatting
        if tok.len() == 3 && tok.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if STOP_TOKENS.contains(&tok) {
            continue;
        }
        tokens.push(tok.to_string());
        if tokens.len() >= 3 {
            break;
        }
    }

    tokens.join(" ")
}

fn title_case_label(key: &str) -> String {
    const UPPER_ACRO: &[&str] = &["adt", "kub", "ymca", "usaa", "hoa", "irs", "at&t", "hbo", "espn", "vpn"];
    const LOWER_SMALL: &[&str] = &["of", "and", "the", "for", "at", "in"];
    key.split_whitespace()
        .enumerate()
        .map(|(i, w)| {
            if UPPER_ACRO.contains(&w) {
                w.to_uppercase()
            } else if i > 0 && LOWER_SMALL.contains(&w) {
                w.to_string()
            } else if w == "pennymac" {
                "PennyMac".to_string()
            } else if w == "p&c" {
                "P&C".to_string()
            } else {
                w.split('-')
                    .map(|part| {
                        let mut chars = part.chars();
                        match chars.next() {
                            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                            None => String::new(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("-")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Derive a clean literal `vendor_pattern` guaranteed to match recent transactions via SQLite `LIKE '%pattern%'`.
fn derive_vendor_pattern(recent_items: &[&ExpenseTxRow], canonical: &str) -> String {
    // 1. Try canonical key directly if it matches >= 80% of recent merchant/raw_description values
    let matches_ratio = |pat: &str| -> f64 {
        if pat.len() < 3 || recent_items.is_empty() {
            return 0.0;
        }
        let pl = pat.to_lowercase();
        let hits = recent_items
            .iter()
            .filter(|x| {
                x.merchant.to_lowercase().contains(&pl)
                    || x.raw_description.to_lowercase().contains(&pl)
            })
            .count();
        hits as f64 / recent_items.len() as f64
    };

    let nice_canonical = title_case_label(canonical);
    if matches_ratio(&nice_canonical) >= 0.8 {
        return nice_canonical;
    }

    // 2. Compute longest case-insensitive common prefix of the recent merchant strings
    if !recent_items.is_empty() {
        let first_clean = PREFIX_RE.replace(recent_items[0].merchant.trim(), "").trim().to_string();
        let mut prefix_len = first_clean.len();
        for item in recent_items.iter().skip(1) {
            let cur = PREFIX_RE.replace(item.merchant.trim(), "").trim().to_string();
            let common = first_clean
                .chars()
                .zip(cur.chars())
                .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
                .count();
            prefix_len = prefix_len.min(common);
        }
        let mut raw_prefix: String = first_clean.chars().take(prefix_len).collect();
        // Trim back off partial words / trailing punctuation / trailing numbers
        raw_prefix = URL_RE.replace_all(&raw_prefix, "").to_string();
        raw_prefix = PHONE_RE.replace_all(&raw_prefix, "").to_string();
        raw_prefix = MMYY_RE.replace_all(&raw_prefix, "").to_string();
        raw_prefix = HASH_NUM_RE.replace_all(&raw_prefix, "").to_string();
        raw_prefix = raw_prefix
            .trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '+')
            .trim()
            .to_string();
        // If we stopped mid-token before a space on the first string, trim back to the last full word
        if raw_prefix.len() < first_clean.len()
            && let Some(next_ch) = first_clean.chars().nth(raw_prefix.len())
            && next_ch.is_ascii_alphanumeric()
            && let Some(last_sp) = raw_prefix.rfind(' ')
            && last_sp >= 3
        {
            raw_prefix.truncate(last_sp);
            raw_prefix = raw_prefix.trim().to_string();
        }
        if raw_prefix.len() >= 3 && matches_ratio(&raw_prefix) >= 0.8 {
            return raw_prefix;
        }
    }

    // 3. Fallback: first canonical token that matches >= 80%
    for tok in canonical.split_whitespace() {
        if tok.len() >= 3 && matches_ratio(tok) >= 0.8 {
            return title_case_label(tok);
        }
    }

    // 4. Last resort: latest merchant stripped of bank prefix (truncated safely)
    recent_items
        .last()
        .map(|x| {
            let s = PREFIX_RE.replace(x.merchant.trim(), "").trim().to_string();
            s.split_whitespace().take(3).collect::<Vec<_>>().join(" ")
        })
        .unwrap_or(nice_canonical)
}

fn circular_day_dist(a: i64, b: i64) -> i64 {
    let diff = (a - b).abs();
    diff.min((30 - diff).abs())
}

fn median_f64(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let mut s = vals.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = s.len() / 2;
    if s.len().is_multiple_of(2) {
        (s[mid - 1] + s[mid]) / 2.0
    } else {
        s[mid]
    }
}

fn advance_calendar_months(last_date: NaiveDate, months: i32, due_day: i64) -> String {
    let total = last_date.year() * 12 + (last_date.month() as i32 - 1) + months;
    let y = total.div_euclid(12);
    let m = (total.rem_euclid(12) + 1) as u32;
    let mut day = due_day.clamp(1, 31) as u32;
    while day > 28 && NaiveDate::from_ymd_opt(y, m, day).is_none() {
        day -= 1;
    }
    NaiveDate::from_ymd_opt(y, m, day)
        .unwrap_or(last_date + chrono::Duration::days(months as i64 * 30))
        .format("%Y-%m-%d")
        .to_string()
}

fn next_due_date_after(last_date: NaiveDate, frequency: &str, due_day: i64) -> String {
    match frequency {
        "weekly" => (last_date + chrono::Duration::days(7))
            .format("%Y-%m-%d")
            .to_string(),
        "biweekly" => (last_date + chrono::Duration::days(14))
            .format("%Y-%m-%d")
            .to_string(),
        "quarterly" => advance_calendar_months(last_date, 3, due_day),
        "semiannual" => advance_calendar_months(last_date, 6, due_day),
        "annual" => advance_calendar_months(last_date, 12, due_day),
        _ => advance_calendar_months(last_date, 1, due_day),
    }
}

/// Core pure-Rust deterministic detector operating over expense and credit rows.
pub fn detect_recurring_bills_from_rows(
    rows: &[ExpenseTxRow],
    credits: &[CreditTxRow],
    existing_bills: &[RecurringBill],
    dismissed: &HashSet<String>,
) -> Vec<DiscoveredBillCandidate> {
    if rows.is_empty() {
        return Vec::new();
    }

    let mut parsed_rows: Vec<(NaiveDate, &ExpenseTxRow)> = rows
        .iter()
        .filter_map(|r| {
            let d = NaiveDate::parse_from_str(&r.tx_date, "%Y-%m-%d").ok()?;
            if r.amount_cents <= 0 {
                return None;
            }
            Some((d, r))
        })
        .collect();

    if parsed_rows.is_empty() {
        return Vec::new();
    }

    parsed_rows.sort_by_key(|(d, _)| *d);
    let latest_ledger_date = parsed_rows.last().map(|(d, _)| *d).unwrap();

    // Group transactions by canonical merchant key
    let mut groups: HashMap<String, Vec<(NaiveDate, &ExpenseTxRow)>> = HashMap::new();
    for (dt, row) in parsed_rows {
        let key = canonical_bill_key(&row.merchant);
        if key.len() < 2 {
            continue;
        }
        groups.entry(key).or_default().push((dt, row));
    }

    let mut candidates = Vec::new();
    // Keep each candidate's recent occurrences `(date, amount_cents, account_id)` for credit-offset pairing
    let mut cand_recent_occs: Vec<Vec<(NaiveDate, i64, Option<String>)>> = Vec::new();

    for (key, items) in groups {
        if items.len() < 2 {
            continue;
        }

        let dates: Vec<NaiveDate> = items.iter().map(|(d, _)| *d).collect();
        let amts: Vec<i64> = items.iter().map(|(_, r)| r.amount_cents).collect();
        let distinct_months: usize = items
            .iter()
            .map(|(d, _)| (d.year(), d.month()))
            .collect::<HashSet<_>>()
            .len();

        let last_date = *dates.last().unwrap();
        let days_since_last = (latest_ledger_date - last_date).num_days();

        let gaps: Vec<f64> = dates
            .windows(2)
            .map(|w| (w[1] - w[0]).num_days() as f64)
            .filter(|&g| g > 0.0)
            .collect();
        if gaps.is_empty() {
            continue;
        }

        let med_gap = median_f64(&gaps);

        // Compute amount stability on the most recent up to 6 occurrences
        let recent_amts: Vec<f64> = amts
            .iter()
            .rev()
            .take(6)
            .map(|&c| c as f64)
            .collect();
        let mean_recent = recent_amts.iter().sum::<f64>() / recent_amts.len() as f64;
        let std_recent = if recent_amts.len() > 1 {
            let var = recent_amts
                .iter()
                .map(|&v| (v - mean_recent).powi(2))
                .sum::<f64>()
                / (recent_amts.len() as f64 - 1.0);
            var.sqrt()
        } else {
            0.0
        };
        let cv = if mean_recent > 0.0 {
            std_recent / mean_recent
        } else {
            1.0
        };

        // Determine billing cadence
        let (frequency, band_lo, band_hi) = if (24.0..=36.0).contains(&med_gap)
            && distinct_months >= 3
            && days_since_last <= 95
        {
            ("monthly", 24.0, 37.0)
        } else if (26.0..=34.0).contains(&med_gap)
            && distinct_months == 2
            && items.len() == 2
            && cv <= 0.02
            && days_since_last <= 65
        {
            // Allow 2-month early detection for brand-new ledgers ONLY when identical amount & tight cadence
            ("monthly", 26.0, 34.0)
        } else if (70.0..=110.0).contains(&med_gap)
            && items.len() >= 3
            && days_since_last <= 145
        {
            ("quarterly", 60.0, 125.0)
        } else if (160.0..=205.0).contains(&med_gap)
            && items.len() >= 2
            && days_since_last <= 230
        {
            ("semiannual", 150.0, 215.0)
        } else if (330.0..=400.0).contains(&med_gap)
            && items.len() >= 2
            && days_since_last <= 400
        {
            ("annual", 330.0, 400.0)
        } else if (12.0..=16.0).contains(&med_gap)
            && items.len() >= 4
            && days_since_last <= 45
        {
            ("biweekly", 11.0, 17.0)
        } else if (6.0..=8.0).contains(&med_gap)
            && items.len() >= 5
            && days_since_last <= 25
        {
            ("weekly", 5.0, 9.0)
        } else {
            continue;
        };

        // Reject frequent retail / coffee / groceries with multiple charges per billing month
        let txs_per_month = items.len() as f64 / distinct_months.max(1) as f64;
        if frequency == "monthly" && txs_per_month > 1.45 {
            continue;
        }

        let gap_hits = gaps
            .iter()
            .filter(|&&g| {
                (band_lo..=band_hi).contains(&g)
                    || (frequency == "monthly" && (54.0..=68.0).contains(&g))
            })
            .count() as f64
            / gaps.len() as f64;

        // Circular day-of-month clustering (handles month boundaries like day 31 <-> day 1)
        let doms: Vec<i64> = dates.iter().map(|d| d.day() as i64).collect();
        let best_day = (1..=31i64)
            .min_by_key(|&cand| {
                doms.iter()
                    .map(|&d| circular_day_dist(d, cand))
                    .sum::<i64>()
            })
            .unwrap_or(1);
        let day_hits = doms
            .iter()
            .filter(|&&d| circular_day_dist(d, best_day) <= 5)
            .count() as f64
            / doms.len() as f64;

        // Strict regularity thresholds per cadence
        match frequency {
            "monthly" => {
                if gap_hits < 0.55 {
                    continue;
                }
                let day_ok = day_hits >= 0.65 || (day_hits >= 0.60 && gap_hits >= 0.75 && distinct_months >= 4);
                if !day_ok {
                    continue;
                }
                if cv > 0.50 {
                    continue;
                }
                // Variable bills (utilities/childcare) require strong cadence/day regularity
                if cv > 0.15 && (day_hits < 0.60 || distinct_months < 4) {
                    continue;
                }
            }
            "quarterly" => {
                if gap_hits < 0.55 || cv > 0.25 {
                    continue;
                }
            }
            "semiannual" => {
                if gap_hits < 0.50 || cv > 0.35 {
                    continue;
                }
            }
            "annual" => {
                if cv > 0.40 {
                    continue;
                }
            }
            "biweekly" | "weekly" => {
                if gap_hits < 0.65 || cv > 0.15 {
                    continue;
                }
            }
            _ => continue,
        }

        // Most common non-Uncategorized category
        let mut cat_counts: HashMap<(&str, &str), usize> = HashMap::new();
        for (_, r) in &items {
            if let (Some(cid), Some(cname)) = (r.category_id.as_deref(), r.category_name.as_deref())
                && cname != "Uncategorized"
            {
                *cat_counts.entry((cid, cname)).or_insert(0) += 1;
            }
        }
        let (category_id, category_name) = cat_counts
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|((cid, cname), _)| (Some(cid.to_string()), Some(cname.to_string())))
            .unwrap_or((None, None));

        // Discretionary dining/groceries/shopping guard: allow only rock-solid fixed subscriptions
        // (e.g. Walmart+ or Uber One if categorized as Shopping/Transportation)
        if matches!(
            category_name.as_deref(),
            Some("Groceries" | "Dining & Coffee" | "Transportation & Fuel" | "Shopping")
        ) && (cv > 0.08 || day_hits < 0.85)
        {
            continue;
        }

        let latest_row = items.last().unwrap().1;
        let latest_amt = *amts.last().unwrap();

        // Filter out already-tracked recurring bills (while allowing distinct account/amount bills like CUB Electric vs CUB Fiber)
        let recent_rows: Vec<&ExpenseTxRow> = items.iter().rev().take(6).map(|(_, r)| *r).collect();
        let already_tracked = existing_bills.iter().any(|b| {
            if b.is_active == 0 {
                return false;
            }
            let Some(matcher) = BillVendorMatcher::from_bill(b) else {
                return false;
            };
            let text_hit = recent_rows
                .iter()
                .take(3)
                .any(|r| matcher.matches(&r.merchant, &r.raw_description));
            if !text_hit {
                return false;
            }
            if let (Some(ba), Some(la)) = (b.account_id.as_deref(), latest_row.account_id.as_deref()) {
                return ba == la;
            }
            // If existing bill has no account_id pinned, treat as same bill only when amount is in the same ballpark
            if b.expected_amount_cents > 0 {
                let rel_diff =
                    (latest_amt - b.expected_amount_cents).abs() as f64 / b.expected_amount_cents as f64;
                rel_diff < 0.50
            } else {
                true
            }
        });
        if already_tracked {
            continue;
        }

        let fingerprint = format!("{key}|{frequency}");
        if dismissed.contains(&fingerprint) {
            continue;
        }

        let vendor_pattern = derive_vendor_pattern(&recent_rows, &key);
        let suggested_name = title_case_label(&key);

        let is_variable = cv > 0.12;
        let expected_amount_cents = if is_variable {
            let last3: Vec<f64> = amts.iter().rev().take(3).map(|&c| c as f64).collect();
            median_f64(&last3).round() as i64
        } else {
            latest_amt
        };
        let avg_amount_cents = (amts.iter().sum::<i64>() as f64 / amts.len() as f64).round() as i64;
        let min_amount_cents = *amts.iter().min().unwrap_or(&latest_amt);
        let max_amount_cents = *amts.iter().max().unwrap_or(&latest_amt);

        let autopay_suggested = latest_row.raw_description.to_lowercase().contains("autopay")
            || latest_row.raw_description.to_lowercase().contains("ach:")
            || day_hits >= 0.80;

        // Confidence score (0.55..=0.99)
        let count_factor = (items.len().min(10) as f64) / 10.0;
        let amount_factor = (1.0 - (cv / 0.50).min(1.0)).max(0.0);
        let timing_factor = if frequency == "monthly" {
            0.5 * gap_hits + 0.5 * day_hits
        } else {
            gap_hits
        };
        let confidence = (0.40 * timing_factor + 0.35 * amount_factor + 0.25 * count_factor)
            .clamp(0.55, 0.99);

        let variability_label = if is_variable {
            "Variable amount"
        } else {
            "Fixed amount"
        };
        let reason = match frequency {
            "monthly" => format!(
                "{} monthly charges • Usually around day {} • {}",
                items.len(),
                best_day,
                variability_label
            ),
            "quarterly" => format!(
                "{} quarterly charges (~every {} days) • {}",
                items.len(),
                med_gap.round() as i64,
                variability_label
            ),
            "semiannual" => format!(
                "{} semi-annual charges (~every 6 months) • {}",
                items.len(),
                variability_label
            ),
            "annual" => format!(
                "{} annual charges (~1x/year) • {}",
                items.len(),
                variability_label
            ),
            "biweekly" => format!(
                "{} biweekly charges (~every 14 days) • {}",
                items.len(),
                variability_label
            ),
            _ => format!(
                "{} weekly charges (~every 7 days) • {}",
                items.len(),
                variability_label
            ),
        };

        let sample_transactions: Vec<BillSampleTx> = items
            .iter()
            .rev()
            .take(4)
            .map(|(_, r)| BillSampleTx {
                tx_date: r.tx_date.clone(),
                merchant: r.merchant.clone(),
                amount_cents: r.amount_cents,
            })
            .collect();

        let recent_occs: Vec<(NaiveDate, i64, Option<String>)> = items
            .iter()
            .rev()
            .take(6)
            .map(|(d, r)| (*d, r.amount_cents, r.account_id.clone()))
            .collect();
        cand_recent_occs.push(recent_occs);

        candidates.push(DiscoveredBillCandidate {
            fingerprint,
            suggested_name,
            vendor_pattern,
            vendor_match_type: "contains".to_string(),
            expected_amount_cents,
            offset_cents: 0,
            offset_pattern: String::new(),
            offset_label: String::new(),
            avg_amount_cents,
            min_amount_cents,
            max_amount_cents,
            frequency: frequency.to_string(),
            due_day: best_day,
            category_id,
            category_name,
            account_id: latest_row.account_id.clone(),
            account_name: latest_row.account_name.clone(),
            occurrences: items.len(),
            distinct_months,
            last_paid_date: last_date.format("%Y-%m-%d").to_string(),
            next_expected_date: next_due_date_after(last_date, frequency, best_day),
            is_variable,
            autopay_suggested,
            confidence,
            reason,
            sample_transactions,
        });
    }

    // Pair recurring card credits / reimbursements (e.g. Amex Platinum Digital Entertainment / Walmart+ / Uber One)
    attach_recurring_credit_offsets(&mut candidates, &cand_recent_occs, credits);

    // Sort highest confidence first, then more occurrences, then larger amount
    candidates.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.occurrences.cmp(&a.occurrences))
            .then_with(|| b.expected_amount_cents.cmp(&a.expected_amount_cents))
    });

    candidates
}

fn attach_recurring_credit_offsets(
    candidates: &mut [DiscoveredBillCandidate],
    cand_recent_occs: &[Vec<(NaiveDate, i64, Option<String>)>],
    credits: &[CreditTxRow],
) {
    if candidates.is_empty() || credits.is_empty() {
        return;
    }

    let parsed_credits: Vec<(NaiveDate, &CreditTxRow)> = credits
        .iter()
        .filter_map(|c| {
            if c.amount_cents <= 0 {
                return None;
            }
            let d = NaiveDate::parse_from_str(&c.tx_date, "%Y-%m-%d").ok()?;
            let lower = format!("{} {}", c.merchant.to_lowercase(), c.raw_description.to_lowercase());
            let looks_like_credit = lower.contains("credit")
                || lower.contains("reimb")
                || lower.contains("rebate")
                || lower.contains("benefit")
                || lower.contains("perk")
                || lower.contains("cash back")
                || lower.contains("cashback");
            if !looks_like_credit {
                return None;
            }
            Some((d, c))
        })
        .collect();

    if parsed_credits.is_empty() {
        return;
    }

    // Score all eligible (candidate_idx, occ_idx, credit_idx) pairs; prefer exact penny matches then closest posting date
    type PairScore = (u8, i64, i64, usize, usize, usize);
    let mut pairs: Vec<PairScore> = Vec::new();
    for (ci, occs) in cand_recent_occs.iter().enumerate() {
        for (oi, (bdate, bamt, bacct)) in occs.iter().enumerate() {
            let Some(ba) = bacct.as_deref() else {
                continue;
            };
            for (ki, (cdate, crow)) in parsed_credits.iter().enumerate() {
                if crow.account_id.as_deref() != Some(ba) {
                    continue;
                }
                let day_delta = (*cdate - *bdate).num_days();
                if !(-2..=10).contains(&day_delta) {
                    continue;
                }
                if crow.amount_cents > *bamt + 50 {
                    continue;
                }
                let amt_diff = (*bamt - crow.amount_cents).abs();
                let exact_bucket = if amt_diff <= 5 { 0u8 } else { 1u8 };
                pairs.push((exact_bucket, amt_diff, day_delta.abs(), ci, oi, ki));
            }
        }
    }

    pairs.sort_unstable();

    let mut used_credit: HashSet<usize> = HashSet::new();
    let mut used_occ: HashSet<(usize, usize)> = HashSet::new();
    // candidate_idx -> Vec<(credit_date, credit_amount, credit_merchant)>
    let mut matched_by_cand: HashMap<usize, Vec<(NaiveDate, i64, &str)>> = HashMap::new();

    for (_, _, _, ci, oi, ki) in pairs {
        if used_credit.contains(&ki) || used_occ.contains(&(ci, oi)) {
            continue;
        }
        used_credit.insert(ki);
        used_occ.insert((ci, oi));
        let (cdate, crow) = parsed_credits[ki];
        matched_by_cand
            .entry(ci)
            .or_default()
            .push((cdate, crow.amount_cents, crow.merchant.trim()));
    }

    for (ci, mut hits) in matched_by_cand {
        let occ_count = cand_recent_occs[ci].len().max(1);
        let min_hits = if occ_count <= 2 { 1 } else { 2 };
        if hits.len() < min_hits || (hits.len() as f64 / occ_count as f64) < 0.45 {
            continue;
        }
        hits.sort_by_key(|(d, _, _)| *d);

        // Pick the most frequent credit merchant label across matched hits
        let mut counts: HashMap<String, (usize, String, i64)> = HashMap::new();
        for (_, camt, cmerch) in &hits {
            let key = cmerch.to_lowercase();
            let entry = counts
                .entry(key)
                .or_insert_with(|| (0, (*cmerch).to_string(), *camt));
            entry.0 += 1;
            entry.2 = *camt; // keep most recent amount since hits is sorted ascending by date
        }

        if let Some((_, (cnt, label, latest_credit_amt))) =
            counts.into_iter().max_by_key(|(_, (cnt, _, _))| *cnt)
            && cnt >= min_hits
        {
            let cand = &mut candidates[ci];
            let capped = latest_credit_amt.min(cand.expected_amount_cents).max(0);
            if capped > 0 {
                cand.offset_cents = capped;
                cand.offset_pattern = label.clone();
                cand.offset_label = label.clone();
                cand.reason = format!("{} • Offset by {}", cand.reason, label);
            }
        }
    }
}

pub async fn load_dismissed_fingerprints(pool: &SqlitePool) -> AppResult<HashSet<String>> {
    let raw = get_setting(pool, DISMISSED_KEY).await?;
    let list: Vec<String> = raw
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    Ok(list.into_iter().collect())
}

pub async fn dismiss_fingerprint(pool: &SqlitePool, fingerprint: &str) -> AppResult<usize> {
    let mut set = load_dismissed_fingerprints(pool).await?;
    set.insert(fingerprint.to_string());
    let mut list: Vec<String> = set.into_iter().collect();
    list.sort();
    let json = serde_json::to_string(&list).map_err(|e| AppError::Internal(e.into()))?;
    set_setting(pool, DISMISSED_KEY, &json).await?;
    Ok(list.len())
}

pub async fn reset_dismissed_fingerprints(pool: &SqlitePool) -> AppResult<()> {
    set_setting(pool, DISMISSED_KEY, "[]").await?;
    Ok(())
}

type ExpenseQueryRow = (
    String,
    String,
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub async fn discover_recurring_bills(pool: &SqlitePool) -> AppResult<DiscoverBillsResponse> {
    let raw_rows: Vec<ExpenseQueryRow> = sqlx::query_as(
        r#"
        SELECT
            t.tx_date,
            t.merchant,
            t.raw_description,
            ABS(t.amount_cents) AS amt,
            t.category_id,
            c.name AS category_name,
            t.account_id,
            a.name AS account_name
        FROM transactions t
        LEFT JOIN categories c ON c.id = t.category_id
        LEFT JOIN accounts a ON a.id = t.account_id
        WHERE t.amount_cents < 0
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND t.tx_date <= date('now', 'localtime', '+7 days')
        ORDER BY t.tx_date ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let rows: Vec<ExpenseTxRow> = raw_rows
        .into_iter()
        .map(
            |(tx_date, merchant, raw_description, amount_cents, category_id, category_name, account_id, account_name)| {
                ExpenseTxRow {
                    tx_date,
                    merchant,
                    raw_description,
                    amount_cents,
                    category_id,
                    category_name,
                    account_id,
                    account_name,
                }
            },
        )
        .collect();

    let credit_raw_rows: Vec<(String, String, String, i64, Option<String>)> = sqlx::query_as(
        r#"
        SELECT
            tx_date,
            merchant,
            raw_description,
            amount_cents,
            account_id
        FROM transactions
        WHERE amount_cents > 0
          AND is_transfer = 0
        ORDER BY tx_date ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let credits: Vec<CreditTxRow> = credit_raw_rows
        .into_iter()
        .map(|(tx_date, merchant, raw_description, amount_cents, account_id)| CreditTxRow {
            tx_date,
            merchant,
            raw_description,
            amount_cents,
            account_id,
        })
        .collect();

    let existing_bills =
        sqlx::query_as::<_, RecurringBill>("SELECT * FROM recurring_bills WHERE is_active = 1")
            .fetch_all(pool)
            .await?;

    let dismissed = load_dismissed_fingerprints(pool).await?;
    let dismissed_count = dismissed.len();

    let candidates =
        detect_recurring_bills_from_rows(&rows, &credits, &existing_bills, &dismissed);

    Ok(DiscoverBillsResponse {
        candidates,
        dismissed_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_tx(date: &str, merchant: &str, cents: i64, cat: &str, acct: &str) -> ExpenseTxRow {
        ExpenseTxRow {
            tx_date: date.to_string(),
            merchant: merchant.to_string(),
            raw_description: merchant.to_string(),
            amount_cents: cents,
            category_id: Some(format!("cat-{cat}")),
            category_name: Some(cat.to_string()),
            account_id: Some(format!("acct-{acct}")),
            account_name: Some(acct.to_string()),
        }
    }

    #[test]
    fn test_discover_fixed_rotating_variable_and_reject_noise() {
        let mut rows = Vec::new();

        // 1. Fixed monthly mortgage (6 months, day 4-5)
        for (d, amt) in [
            ("2026-06-04", 218_342),
            ("2026-07-06", 218_342),
            ("2026-08-04", 218_342),
            ("2026-09-04", 214_420),
            ("2026-10-05", 214_420),
            ("2026-11-04", 214_420),
        ] {
            rows.push(mk_tx(d, "Ach:pennymac -cash", amt, "Housing & Rent", "checking"));
        }

        // 2. Rotating invoice-code subscription (Google Fi)
        for (d, code) in [
            ("2026-07-19", "D6VM67"),
            ("2026-08-19", "7WSJBK"),
            ("2026-09-19", "4XDSJ6"),
            ("2026-10-19", "NBLC3V"),
            ("2026-11-19", "K9PQ2M"),
        ] {
            rows.push(mk_tx(
                d,
                &format!("Google *fi {code} G.co/helppay# CA"),
                4_860,
                "Subscriptions",
                "amex",
            ));
        }

        // 3. Variable monthly utility (Hillcrest-Vale water bill, days 24-26)
        for (d, amt) in [
            ("2026-06-24", 11_488),
            ("2026-07-24", 9_930),
            ("2026-08-25", 5_508),
            ("2026-09-24", 8_109),
            ("2026-10-26", 6_548),
            ("2026-11-24", 7_069),
        ] {
            rows.push(mk_tx(d, "Ach:hillcrest-vale - Ums Bill", amt, "Utilities", "checking"));
        }

        // 4. Frequent coffee shop noise (multiple times per month, random days & amounts -> MUST be rejected)
        for (d, amt) in [
            ("2026-09-04", 808),
            ("2026-09-10", 1361),
            ("2026-09-19", 595),
            ("2026-10-02", 1169),
            ("2026-10-15", 759),
            ("2026-10-28", 1519),
            ("2026-11-04", 808),
            ("2026-11-12", 1349),
            ("2026-11-22", 595),
        ] {
            rows.push(mk_tx(d, "Sunrise Coffee 800-5550100 TN", amt, "Dining & Coffee", "visa"));
        }

        // 5. Already-tracked CUB Electric ($182 on checking) vs distinct CUB Fiber ($65 on visa)
        for d in ["2026-07-02", "2026-08-03", "2026-09-01", "2026-10-05", "2026-11-03"] {
            rows.push(mk_tx(d, "Ach:metro Util Board -cub Paymnt", 18_200, "Utilities", "checking"));
        }
        for d in ["2026-07-01", "2026-08-01", "2026-09-01", "2026-10-01", "2026-11-02"] {
            rows.push(mk_tx(d, "Cub 800-5550199 TN", 6_500, "Utilities", "visa"));
        }

        // 6. Card-credit reimbursed subscription (Peacock $14.22 + Amex Digital Entertainment Credit +$14.22)
        //    alongside a same-day uncredited subscription (Patreon $9.06) to ensure 1-to-1 exact pairing.
        let mut credits = Vec::new();
        for d in ["2026-08-01", "2026-09-01", "2026-10-01", "2026-11-01"] {
            rows.push(mk_tx(d, "Peacock New York City NY", 1_422, "Entertainment", "amex"));
            rows.push(mk_tx(d, "Patreon* Membership 523885 San Francisco CA", 906, "Entertainment", "amex"));
            credits.push(CreditTxRow {
                tx_date: d.to_string(),
                merchant: "Platinum Digital Entertainment Credit".to_string(),
                raw_description: "Platinum Digital Entertainment Credit".to_string(),
                amount_cents: 1_422,
                account_id: Some("acct-amex".to_string()),
            });
        }

        let existing = vec![RecurringBill {
            id: "b1".to_string(),
            name: "Electric".to_string(),
            vendor_pattern: "CUB".to_string(),
            vendor_match_type: "contains".to_string(),
            category_id: None,
            account_id: None,
            expected_amount_cents: 17_500,
            offset_cents: 0,
            offset_pattern: String::new(),
            offset_label: String::new(),
            frequency: "monthly".to_string(),
            due_day: 15,
            autopay: 1,
            is_active: 1,
            notes: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
            anchor_date: None,
        }];

        let cands =
            detect_recurring_bills_from_rows(&rows, &credits, &existing, &HashSet::new());
        let names: Vec<&str> = cands.iter().map(|c| c.suggested_name.as_str()).collect();

        assert!(names.contains(&"PennyMac"), "expected PennyMac in {names:?}");
        assert!(names.contains(&"Google Fi"), "expected Google Fi in {names:?}");
        assert!(names.contains(&"Hillcrest-Vale"), "expected Hillcrest-Vale in {names:?}");
        assert!(names.contains(&"Cub"), "expected CUB Fiber ($65) to still be found in {names:?}");
        assert!(names.contains(&"Peacock"), "expected Peacock in {names:?}");
        assert!(
            !names.iter().any(|n| n.to_lowercase().contains("scooters")),
            "coffee shop should be rejected: {names:?}"
        );
        assert!(
            !names.iter().any(|n| n.to_lowercase().contains("metro util")),
            "already-tracked CUB Electric should be suppressed: {names:?}"
        );

        let gfi = cands.iter().find(|c| c.suggested_name == "Google Fi").unwrap();
        assert_eq!(gfi.due_day, 19);
        assert_eq!(gfi.expected_amount_cents, 4_860);
        assert_eq!(gfi.vendor_pattern.to_lowercase(), "google *fi");
        assert_eq!(gfi.offset_cents, 0);

        let peacock = cands.iter().find(|c| c.suggested_name == "Peacock").unwrap();
        assert_eq!(peacock.expected_amount_cents, 1_422);
        assert_eq!(peacock.offset_cents, 1_422);
        assert_eq!(peacock.offset_pattern, "Platinum Digital Entertainment Credit");

        let patreon = cands
            .iter()
            .find(|c| c.suggested_name.to_lowercase().contains("patreon"))
            .unwrap();
        assert_eq!(patreon.offset_cents, 0);
    }
}
