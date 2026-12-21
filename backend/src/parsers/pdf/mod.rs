mod institutions;
mod investments;
mod mortgage;
mod paystub;
mod statements;
mod tax;

#[cfg(test)]
mod tests;

pub use investments::classify_holding_asset_class;
pub use mortgage::parse_mortgage_statement;
pub use paystub::parse_paystub_text;
pub use statements::{parse_bill_text, parse_statement_text};
pub use tax::{parse_tax_return_text, parse_w2_text};

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use chrono::{Datelike, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::db::models::ParserProfile;
use crate::parsers::{parse_date_flexible, parse_money_cents, ParsedDocument};

use self::institutions::{
    parse_ally_statement, parse_amex_statement, parse_m1_hysa_statement, parse_uwcu_statement,
    parse_uwcu_visa_statement,
};
use self::investments::{
    parse_apex_m1_ira_statement, parse_m1_brokerage_statement, parse_schwab_401k_statement,
};
use self::paystub::parse_ornl_two_column_paystub;
use self::statements::parse_with_custom_template;

/// Matches formatted ($1,234.56), unformatted (8155.12), leading-dot (.26), trailing minus (195.00-),
/// and accounting parens ($(2,731.60) or (6.50)).
pub(super) const MONEY_RE: &str =
    r"[\-+]?\$?\(?\s*\$?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d{2})\)?-?|\.\d{2}-?";

static MONEY_TOKENS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[\-+]?\$?\(\s*\$?(?:\d{1,3}(?:,\d{3})+|\d+)\.\d{2}\s*\)|[\-+]?\$?(?:\d{1,3}(?:,\d{3})+|\d+)\.\d{2}-?|\.\d{2}-?",
    )
    .unwrap()
});

static PERIOD_RANGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    let date_pat = r"(?:\d{1,2}/\d{1,2}/\d{2,4}|\d{4}-\d{2}-\d{2}|[A-Za-z]{3,9}\s+\d{1,2},?\s+\d{4})";
    Regex::new(&format!(
        r"(?i)({date_pat})\s+(?:to|thru|through|-|–)\s+({date_pat})"
    ))
    .unwrap()
});

static YEAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(20[1-3][0-9])\b").unwrap());
static SHORT_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:statement\s+date|date\s+paid|period\s+ending)[^\r\n]*\b\d{1,2}/\d{1,2}/(\d{2})\b")
        .unwrap()
});
static LAST_FOUR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:account(?:\s*number|\s*#)?|card\s*ending\s*in|ending\s*in)\s*[:#]?\s*(?:[A-Za-z0-9xX*\-]+[\s\-]*)*?(\d{4})\b",
    )
    .unwrap()
});

static KNOWN_INSTITUTIONS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    [
        ("M1 Finance", r"(?i)(m1:\s*the\s*finance\s*super\s*app|\bm1\s+finance\b|\bm1\s+cash\s+account\b|\bm1\s+individual\s+brokerage\b)"),
        ("UW Credit Union", r"(?i)(\buw\s+credit\s+union\b|\buwcu\.org\b|\buwcu\b)"),
        ("Charles Schwab", r"(?i)(schwab\s+retirement\s+plan|workplace\.schwab\.com|\bcharles\s+schwab\b)"),
        ("UT-Battelle (ORNL)", r"(?i)(\but-battelle\b|payroll\s+systems\s+and\s+operations.*oak\s+ridge|\bornl\b)"),
        ("JPMorgan Chase", r"(?i)(\bjpmorgan\s+chase\b|\bchase\s+bank\b|\bchase\s+sapphire\b|\bchase\s+freedom\b|\bchase\.com\b)"),
        ("American Express", r"(?i)(\bamerican\s+express\b|\bamex\.com\b)"),
        ("Capital One", r"(?i)\bcapital\s+one\b"),
        ("Bank of America", r"(?i)\bbank\s+of\s+america\b"),
        ("Citibank", r"(?i)(\bcitibank\b|\bciti\s+cards\b|\bciti\.com\b)"),
        ("Discover", r"(?i)(\bdiscover\s+card\b|\bdiscover\s+bank\b)"),
        ("Fidelity", r"(?i)(\bfidelity\s+investments\b|\bfidelity\s+brokerage\b|\bfidelity\.com\b)"),
        ("Vanguard", r"(?i)(\bthe\s+vanguard\s+group\b|\bvanguard\.com\b)"),
        ("Wells Fargo", r"(?i)\bwells\s+fargo\b"),
        ("Apple Card", r"(?i)(\bapple\s+card\b|goldman\s+sachs\s+bank)"),
        ("Ally Bank", r"(?i)\bally\s+bank\b"),
        ("SoFi", r"(?i)(\bsofi\s+bank\b|\bsofi\s+securities\b)"),
        ("USAA", r"(?i)\busaa\s+federal\s+savings\b"),
        ("First Command", r"(?i)\bfirst\s+command\s+bank\b"),
    ]
    .into_iter()
    .map(|(name, pat)| (name, Regex::new(pat).unwrap()))
    .collect()
});

static DYNAMIC_REGEX_CACHE: LazyLock<Mutex<HashMap<String, Regex>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Compiles and caches label-interpolated regexes so repeated parser runs avoid recompilation.
pub(super) fn cached_regex(pattern: &str) -> Option<Regex> {
    if let Ok(guard) = DYNAMIC_REGEX_CACHE.lock()
        && let Some(re) = guard.get(pattern)
    {
        return Some(re.clone());
    }
    let compiled = Regex::new(pattern).ok()?;
    if let Ok(mut guard) = DYNAMIC_REGEX_CACHE.lock()
        && guard.len() < 512
    {
        guard.insert(pattern.to_string(), compiled.clone());
    }
    Some(compiled)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfRegexTemplate {
    /// Regex that must match the document text for this profile to apply
    pub detect_pattern: String,
    /// Optional regex with capture group 1 = statement / pay / due date
    #[serde(default)]
    pub date_regex: Option<String>,
    /// Optional regex with capture group 1 = ending balance / amount due
    #[serde(default)]
    pub balance_regex: Option<String>,
    /// Optional regex with 3 capture groups: (date, description, amount)
    #[serde(default)]
    pub transaction_regex: Option<String>,
    #[serde(default)]
    pub invert_sign: bool,
}

/// Deterministically extract layout-preserving text from a PDF using `pdftotext -layout`.
pub fn extract_pdf_layout_text(path: &Path) -> anyhow::Result<String> {
    let output = Command::new("pdftotext")
        .arg("-layout")
        .arg(path)
        .arg("-")
        .output();

    match output {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            anyhow::bail!("pdftotext failed: {}", stderr.trim())
        }
        Err(err) => {
            anyhow::bail!(
                "pdftotext binary not available ({err}). Install poppler-utils to parse PDFs."
            )
        }
    }
}

fn is_form_1040(lower: &str) -> bool {
    lower.contains("u.s. individual income tax return")
        || (lower.contains("form 1040")
            && (lower.contains("adjusted gross income") || lower.contains("taxable income")))
}

fn is_w2_form(lower: &str) -> bool {
    (lower.contains("wage and tax statement") || lower.contains("form w-2"))
        && (lower.contains("wages, tips") || lower.contains("federal income tax withheld"))
}

/// Ally's own statements, not other banks' statements listing "ALLY BANK" transfers.
fn is_ally_statement(lower: &str) -> bool {
    lower.contains("ally bank member fdic") || lower.contains("877-247-ally")
}

fn is_mortgage_statement(lower: &str) -> bool {
    lower.contains("unpaid principal balance")
        || lower.contains("mortgage activity statement")
        || (lower.contains("escrow balance") && lower.contains("loan number"))
}

/// Classify layout text into paystub, bill, statement, or balance_statement deterministically.
pub fn classify_document_text(text: &str, filename: &str) -> &'static str {
    let lower = format!("{}\n{}", filename.to_lowercase(), text.to_lowercase());

    // Tax Returns (Form 1040) — check before paystub since Form 1040 mentions social security/medicare/federal income tax
    if is_form_1040(&lower) {
        return "tax_return";
    }

    // W-2 Wage and Tax Statements — check before paystub
    if is_w2_form(&lower) {
        return "w2";
    }

    let paystub_signals = [
        "gross pay",
        "total gross",
        "net pay",
        "earnings statement",
        "statement of earnings and deductions",
        "pay stub",
        "paystub",
        "pay statement",
        "federal income tax",
        "fed withholding",
        "federal withholding",
        "oasdi",
        "social security",
        "fed social secu",
        "medicare",
        "401(k)",
        "401k",
        "ytd gross",
        "pay period",
        "date paid",
    ];
    let paystub_score: usize = paystub_signals
        .iter()
        .filter(|kw| lower.contains(*kw))
        .count();
    if paystub_score >= 3 {
        return "paystub";
    }

    // Investment / Retirement account balance statements
    if lower.contains("schwab retirement plan services")
        || lower.contains("workplace.schwab.com")
        || lower.contains("apex clearing corporation")
        || (lower.contains("m1: the finance super app") && lower.contains("brokerage account"))
    {
        return "balance_statement";
    }

    // Mortgage Periodic Billing Statements (CFPB standard: PennyMac, Rocket, Chase, Mr. Cooper, etc.)
    if is_mortgage_statement(&lower) {
        return "mortgage";
    }

    let bill_signals = [
        "amount due",
        "total amount due",
        "payment due date",
        "due date",
        "billing period",
        "service address",
        "electric service",
        "gas service",
        "water service",
        "internet service",
        "utility bill",
        "monthly bill",
        "kwh",
        "therms",
    ];
    let bill_score: usize = bill_signals.iter().filter(|kw| lower.contains(*kw)).count();

    let stmt_signals = [
        "statement period",
        "statement of account",
        "account summary",
        "previous balance",
        "new balance",
        "ending balance",
        "closing balance",
        "opening balance",
        "purchases",
        "payments and credits",
        "withdrawals",
        "deposits and additions",
        "portfolio value",
        "account value",
    ];
    let stmt_score: usize = stmt_signals.iter().filter(|kw| lower.contains(*kw)).count();

    let has_tx_table_hint = lower.contains("purchases")
        || lower.contains("transaction")
        || lower.contains("deposits")
        || lower.contains("withdrawals")
        || lower.contains("account activity")
        || lower.contains("all transactions by date");

    if bill_score >= 2 && !has_tx_table_hint && bill_score >= stmt_score {
        return "bill";
    }
    if stmt_score >= 2 || has_tx_table_hint {
        return "statement";
    }
    if bill_score >= 1 {
        return "bill";
    }

    "statement"
}

pub(super) fn extract_money_tokens(s: &str) -> Vec<i64> {
    MONEY_TOKENS_RE
        .find_iter(s)
        .filter_map(|m| parse_money_cents(m.as_str()))
        .collect()
}

pub(super) fn first_money_after_label(text: &str, labels: &[&str]) -> Option<i64> {
    for label in labels {
        let pattern = format!(r"(?im){label}[^\r\n$0-9\-\.\(]*({MONEY_RE})");
        if let Some(re) = cached_regex(&pattern)
            && let Some(cap) = re.captures(text)
            && let Some(val) = parse_money_cents(&cap[1])
        {
            return Some(val);
        }
    }
    None
}

pub(super) fn first_date_after_label(
    text: &str,
    labels: &[&str],
    default_year: Option<i32>,
) -> Option<String> {
    for label in labels {
        let pattern = format!(
            r"(?im){label}[:\s#\-]*([0-9]{{1,2}}[/-][0-9]{{1,2}}[/-][0-9]{{2,4}}|[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}|[A-Za-z]{{3,9}}\s+[0-9]{{1,2}},?\s+[0-9]{{4}})"
        );
        if let Some(re) = cached_regex(&pattern)
            && let Some(cap) = re.captures(text)
            && let Some(date) = parse_date_flexible(&cap[1], default_year)
        {
            return Some(date);
        }
    }
    None
}

/// Extract `(start_date, end_date)` from common period ranges:
/// "11/01/2026 to 11/30/2026", "JULY 1, 2026 TO SEPTEMBER 30, 2026", "November 1, 2026 - November 30, 2026"
pub(super) fn extract_period_dates(text: &str) -> (Option<String>, Option<String>) {
    let head: String = text.lines().take(70).collect::<Vec<_>>().join("\n");
    if let Some(cap) = PERIOD_RANGE_RE.captures(&head) {
        let start_d = parse_date_flexible(&cap[1], None);
        let end_d = parse_date_flexible(&cap[2], None);
        return (start_d, end_d);
    }
    (None, None)
}

/// Extract end date from common period ranges:
/// "11/01/2026 to 11/30/2026", "JULY 1, 2026 TO SEPTEMBER 30, 2026", "November 1, 2026 - November 30, 2026"
pub(super) fn extract_period_end_date(text: &str) -> Option<String> {
    extract_period_dates(text).1
}

pub(super) fn detect_year_from_text(text: &str) -> Option<i32> {
    detect_year_from_text_as_of(text, crate::date_util::current_year())
}

/// Most frequent 4-digit year in the document head. Deterministic: ties go to the later
/// year. Years after `current_year` are ignored when any other year is present, since a
/// statement cannot be dated in the future but often mentions future dates (e.g. "changes
/// effective 02/01/2027" on a November 2026 statement).
fn detect_year_from_text_as_of(text: &str, current_year: i32) -> Option<i32> {
    let head: String = text.lines().take(80).collect::<Vec<_>>().join("\n");
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for cap in YEAR_RE.captures_iter(&head) {
        if let Ok(y) = cap[1].parse::<i32>() {
            *counts.entry(y).or_insert(0) += 1;
        }
    }
    if counts.keys().any(|y| *y <= current_year) {
        counts.retain(|y, _| *y <= current_year);
    }
    if let Some((y, _)) = counts.into_iter().max_by_key(|(y, c)| (*c, *y)) {
        return Some(y);
    }
    if let Some(cap) = SHORT_YEAR_RE.captures(&head)
        && let Ok(yy) = cap[1].parse::<i32>()
    {
        return Some(2000 + yy);
    }
    None
}

/// Resolve a statement row date against the statement closing date.
///
/// Dates written with a year are returned as-is. Yearless dates (`11/05`, `Nov 05`) take
/// the closing date's year, rolling back one year when that would put them more than 15
/// days after closing, so `12/27` on a `2026-01-25` statement becomes `2025-12-27`.
/// Without a closing date, falls back to `fallback_year`.
pub(super) fn resolve_statement_row_date(
    raw: &str,
    closing: Option<NaiveDate>,
    fallback_year: Option<i32>,
) -> Option<String> {
    let Some(close) = closing else {
        return parse_date_flexible(raw, fallback_year);
    };
    // If the default year doesn't change the result, the row carries its own year.
    let probe = parse_date_flexible(raw, Some(2000));
    if probe.is_some() && probe == parse_date_flexible(raw, Some(2004)) {
        return probe;
    }
    let latest_allowed = close + chrono::Duration::days(15);
    [close.year(), close.year() - 1].into_iter().find_map(|yr| {
        let d = parse_date_flexible(raw, Some(yr))?;
        let nd = NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()?;
        (nd <= latest_allowed).then_some(d)
    })
}

/// Builds [`StagedTransaction`]s for statement activity rows, numbering repeats of the same
/// (date, amount, description) so each gets a distinct, stable dedup hash.
#[derive(Default)]
pub(super) struct ActivityRows {
    seen: HashMap<(String, i64, String), usize>,
    pub rows: Vec<crate::parsers::StagedTransaction>,
}

impl ActivityRows {
    pub fn push(
        &mut self,
        tx_date: String,
        merchant: String,
        raw_description: String,
        amount_cents: i64,
        is_transfer: bool,
        external_tx_id: Option<String>,
    ) {
        let key = (tx_date.clone(), amount_cents, raw_description.to_lowercase());
        let occurrence = *self.seen.entry(key).and_modify(|c| *c += 1).or_insert(0);
        let dedup_hash = crate::parsers::compute_tx_dedup_hash(
            &tx_date,
            amount_cents,
            &raw_description,
            occurrence,
        );
        self.rows.push(crate::parsers::StagedTransaction {
            tx_date,
            post_date: None,
            merchant,
            raw_description,
            amount_cents,
            category_id: None,
            category_name: None,
            is_transfer,
            external_tx_id,
            dedup_hash,
            is_duplicate: false,
            include: true,
            notes: String::new(),
        });
    }

    pub fn total(&self) -> i64 {
        self.rows.iter().map(|t| t.amount_cents).sum()
    }
}

/// Formats cents as `$1,234.56` / `-$1,234.56` for parser warnings.
pub(super) fn fmt_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let dollars = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in dollars.chars().enumerate() {
        if i > 0 && (dollars.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{sign}${grouped}.{:02}", abs % 100)
}

/// Word-boundary institution detector (never matches "chase" inside "purchase"!).
pub(super) fn detect_institution(text: &str) -> Option<String> {
    let head: String = text.lines().take(120).collect::<Vec<_>>().join("\n");
    for (name, re) in KNOWN_INSTITUTIONS.iter() {
        if re.is_match(&head) || re.is_match(text) {
            return Some((*name).to_string());
        }
    }
    None
}

pub(super) fn detect_account_last_four(text: &str) -> Option<String> {
    let head: String = text.lines().take(80).collect::<Vec<_>>().join("\n");
    LAST_FOUR_RE.captures(&head).map(|cap| cap[1].to_string())
}

pub fn parse_pdf_text(
    text: &str,
    filename: &str,
    custom_profiles: &[ParserProfile],
    forced_kind: Option<&str>,
) -> ParsedDocument {
    // 1. Check user-defined custom PDF regex templates first
    for profile in custom_profiles
        .iter()
        .filter(|p| p.format.starts_with("pdf_"))
    {
        if let Ok(tmpl) = serde_json::from_str::<PdfRegexTemplate>(&profile.config_json)
            && let Ok(det_re) = Regex::new(&tmpl.detect_pattern)
            && det_re.is_match(text)
        {
            return parse_with_custom_template(text, profile, &tmpl);
        }
    }

    // 2. Try dedicated high-precision built-in institution parsers unless caller explicitly forced a different kind
    let lower = text.to_lowercase();

    if (forced_kind.is_none() || forced_kind == Some("tax_return")) && is_form_1040(&lower) {
        return parse_tax_return_text(text, filename);
    }

    if (forced_kind.is_none() || forced_kind == Some("w2")) && is_w2_form(&lower) {
        return parse_w2_text(text, filename);
    }

    if (forced_kind.is_none() || forced_kind == Some("mortgage")) && is_mortgage_statement(&lower) {
        return parse_mortgage_statement(text);
    }

    if (forced_kind.is_none() || forced_kind == Some("paystub"))
        && (lower.contains("statement of earnings and deductions")
            || (lower.contains("date paid")
                && lower.contains("earnings")
                && lower.contains("deductions")))
    {
        return parse_ornl_two_column_paystub(text, filename);
    }

    if forced_kind.is_none() || forced_kind == Some("statement") {
        if lower.contains("americanexpress.com")
            || lower.contains("american express")
            || (lower.contains("pay over time") && lower.contains("payments details"))
        {
            return parse_amex_statement(text);
        }
        if lower.contains("uwcu.org") || lower.contains("uw credit union") {
            if lower.contains("credit limit")
                || lower.contains("minimum payment due")
                || lower.contains("statement closing date")
                || lower.contains("annual percentage rate")
                || filename.to_lowercase().contains("visa")
            {
                return parse_uwcu_visa_statement(text, filename);
            }
            return parse_uwcu_statement(text);
        }
        if (lower.contains("m1: the finance super app") || lower.contains("m1 finance"))
            && lower.contains("m1 cash account")
        {
            return parse_m1_hysa_statement(text);
        }
    }

    // Ally deposit statements, with or without activity (interest-only months are still
    // statements: the interest row explains the balance change).
    if (forced_kind.is_none()
        || matches!(forced_kind, Some("statement") | Some("balance_statement")))
        && is_ally_statement(&lower)
    {
        return parse_ally_statement(text);
    }

    if forced_kind.is_none() || forced_kind == Some("balance_statement") {
        if lower.contains("schwab retirement plan services")
            || lower.contains("workplace.schwab.com")
        {
            return parse_schwab_401k_statement(text);
        }
        if lower.contains("apex clearing corporation") {
            return parse_apex_m1_ira_statement(text);
        }
        if (lower.contains("m1: the finance super app") || lower.contains("m1 finance"))
            && (lower.contains("brokerage account") || lower.contains("total portfolio"))
        {
            return parse_m1_brokerage_statement(text);
        }
    }

    // 3. Fall back to upgraded generic classifiers & layout parsers
    let kind = forced_kind.unwrap_or_else(|| classify_document_text(text, filename));
    match kind {
        "paystub" => parse_paystub_text(text, filename),
        "bill" => parse_bill_text(text, filename),
        "mortgage" => parse_mortgage_statement(text),
        "w2" => parse_w2_text(text, filename),
        "tax_return" => parse_tax_return_text(text, filename),
        "balance_statement" => {
            let mut doc = parse_statement_text(text, filename);
            doc.document_kind = "balance_statement".to_string();
            doc.transactions.clear();
            doc
        }
        "statement" => {
            let mut doc = parse_statement_text(text, filename);
            if forced_kind == Some("statement") {
                doc.document_kind = "statement".to_string();
            }
            doc
        }
        _ => parse_statement_text(text, filename),
    }
}
