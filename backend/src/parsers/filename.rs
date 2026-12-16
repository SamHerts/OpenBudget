use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;

use crate::date_util::last_day_of_month_str;

/// Deterministic metadata hints extracted from descriptive filenames such as:
/// - "Samuel M1 Roth IRA - November 2026.pdf"
/// - "Samuel Schwab 401k - September 2026.pdf"
/// - "Samuel M1 HYSA - October 2026.pdf"
/// - "26.11 - November Paystub.pdf"
/// - "Personal-Statement-2026-11-30.pdf"
/// - "Elisabeth Chase Sapphire 4821 - 2026-11.csv"
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilenameHints {
    pub suggested_account_name: Option<String>,
    pub suggested_account_type: Option<String>,
    pub detected_institution: Option<String>,
    pub document_kind: Option<String>,
    pub fallback_date: Option<String>,
    pub last_four: Option<String>,
}

static INSTITUTION_PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    [
        ("M1 Finance", r"(?i)\bm1\b"),
        ("Charles Schwab", r"(?i)\bschwab\b"),
        ("UW Credit Union", r"(?i)(\buwcu\b|\buw\s+credit\s+union\b)"),
        ("JPMorgan Chase", r"(?i)\bchase\b"),
        ("American Express", r"(?i)(\bamex\b|\bamerican\s+express\b)"),
        ("Capital One", r"(?i)\bcapital\s*one\b"),
        ("Bank of America", r"(?i)(\bbofa\b|\bbank\s+of\s+america\b)"),
        ("Citibank", r"(?i)\bciti(?:bank)?\b"),
        ("Discover", r"(?i)\bdiscover\b"),
        ("Fidelity", r"(?i)\bfidelity\b"),
        ("Vanguard", r"(?i)\bvanguard\b"),
        ("Ally Bank", r"(?i)\bally\b"),
        ("SoFi", r"(?i)\bsofi\b"),
        ("USAA", r"(?i)\busaa\b"),
        ("Apple Card", r"(?i)\bapple\s*card\b"),
        ("Wells Fargo", r"(?i)\bwells\s*fargo\b"),
        ("Optum Bank", r"(?i)\boptum\b"),
        ("First Command", r"(?i)\bfirst\s*command\b"),
        ("PennyMac", r"(?i)\bpennymac\b"),
    ]
    .into_iter()
    .map(|(name, pat)| (name, Regex::new(pat).unwrap()))
    .collect()
});

static ACCOUNT_TYPE_PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    [
        ("retirement", r"(?i)(\b401\(?k\)?\b|\b403\(?b\)?\b|\broth\s*ira\b|\btrad(?:itional)?\s*ira\b|\bira\b|\bpension\b|\btsp\b)"),
        ("hsa", r"(?i)(\bhsa\b|\bhealth\s*savings\b)"),
        ("savings", r"(?i)(\bhysa\b|\bsavings\b|\bcash\s*account\b|\bhigh[- ]?yield\b)"),
        ("investment", r"(?i)(\binvestment\b|\bbrokerage\b|\btaxable\b|\bportfolio\b)"),
        ("credit_card", r"(?i)(\bcredit\s*card\b|\bvisa\b|\bmastercard\b|\bsapphire\b|\bfreedom\b|\bamex\b|\bdiscover\b|\bapple\s*card\b|\bventure\b|\bquicksilver\b)"),
        ("mortgage", r"(?i)\bmortgage\b"),
        ("loan", r"(?i)(\bloan\b|\bauto\s*loan\b|\bstudent\s*loan\b)"),
        ("checking", r"(?i)\bchecking\b"),
    ]
    .into_iter()
    .map(|(atype, pat)| (atype, Regex::new(pat).unwrap()))
    .collect()
});

static KIND_W2_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\bw-?2\b|\bwage\s+and\s+tax\b)").unwrap());
static KIND_1040_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\b1040\b|\btax\s*return\b|\bfederal\s*return\b|\birs\s*return\b)").unwrap()
});
static KIND_MORTGAGE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\bmortgage\b|\bpennymac\b)").unwrap());
static KIND_PAYSTUB_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\bpay\s*stub\b|\bpaystub\b|\bpay\s*statement\b|\bearnings\b)").unwrap()
});
static KIND_BILL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\bbill\b|\binvoice\b|\butility\b|\belectric\b|\bwater\b|\binternet\b|\bgas\s+bill\b)")
        .unwrap()
});

static FULL_ISO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(20[1-3]\d)[-_](\d{2})[-_](\d{2})\b").unwrap());
static MONTH_YR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:t|tember)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)\s+(20[1-3]\d)\b")
        .unwrap()
});
static YM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(20[1-3]\d)[-_](0[1-9]|1[0-2])\b").unwrap());
static YYMM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d{2})\.(0[1-9]|1[0-2])\b").unwrap());
static YEAR_ONLY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(20[1-3]\d)\b").unwrap());
static LAST4_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:xx|x|\*+|#|\bending\s+in\s+|\s)(\d{4})\b").unwrap());
static GENERIC_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)[\s\-_]*(?:\b(?:statement|activity|transactions|export|summary|download|report)\b[\s\-_]*)+$",
    )
    .unwrap()
});

fn month_name_to_num(name: &str) -> Option<u32> {
    match name.to_lowercase().as_str() {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

fn detect_institution_from_filename(lower: &str) -> Option<String> {
    for (name, re) in INSTITUTION_PATTERNS.iter() {
        if re.is_match(lower) {
            return Some((*name).to_string());
        }
    }
    None
}

fn detect_account_type_from_filename(lower: &str) -> Option<String> {
    for (atype, re) in ACCOUNT_TYPE_PATTERNS.iter() {
        if re.is_match(lower) {
            return Some((*atype).to_string());
        }
    }
    None
}

fn detect_kind_from_filename(lower: &str, acct_type: Option<&str>) -> Option<String> {
    if KIND_W2_RE.is_match(lower) {
        return Some("w2".to_string());
    }
    if KIND_1040_RE.is_match(lower) {
        return Some("tax_return".to_string());
    }
    if KIND_MORTGAGE_RE.is_match(lower) {
        return Some("mortgage".to_string());
    }
    if KIND_PAYSTUB_RE.is_match(lower) {
        return Some("paystub".to_string());
    }
    if KIND_BILL_RE.is_match(lower) {
        return Some("bill".to_string());
    }
    if matches!(acct_type, Some("retirement" | "investment")) {
        return Some("balance_statement".to_string());
    }
    None
}

pub fn parse_filename_hints(original_filename: &str) -> FilenameHints {
    let mut hints = FilenameHints::default();

    // Strip directory path & file extension
    let base = original_filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(original_filename);
    let stem = match base.rfind('.') {
        Some(idx) if idx > 0 => &base[..idx],
        _ => base,
    };

    let lower = stem.to_lowercase().replace('_', " ");
    hints.detected_institution = detect_institution_from_filename(&lower);
    hints.suggested_account_type = detect_account_type_from_filename(&lower);
    hints.document_kind = detect_kind_from_filename(&lower, hints.suggested_account_type.as_deref());

    // Extract date and strip date tokens from a working copy so we can recover the clean account label
    let mut cleaned = stem.to_string();

    // 1. Full YYYY-MM-DD or YYYY_MM_DD
    if let Some(cap) = FULL_ISO_RE.captures(&cleaned) {
        let y: i32 = cap[1].parse().unwrap_or(0);
        let m: u32 = cap[2].parse().unwrap_or(0);
        let d: u32 = cap[3].parse().unwrap_or(0);
        if let Some(nd) = NaiveDate::from_ymd_opt(y, m, d) {
            hints.fallback_date = Some(nd.format("%Y-%m-%d").to_string());
        }
        cleaned = FULL_ISO_RE.replace_all(&cleaned, "").to_string();
    }

    // 2. Month YYYY (e.g. "November 2026", "Sept 2026")
    if let Some(cap) = MONTH_YR_RE.captures(&cleaned) {
        if hints.fallback_date.is_none()
            && let (Some(m), Ok(y)) = (month_name_to_num(&cap[1]), cap[2].parse::<i32>())
        {
            hints.fallback_date = last_day_of_month_str(y, m);
        }
        cleaned = MONTH_YR_RE.replace_all(&cleaned, "").to_string();
    }

    // 3. YYYY-MM (e.g. "2026-11")
    if let Some(cap) = YM_RE.captures(&cleaned) {
        if hints.fallback_date.is_none()
            && let (Ok(y), Ok(m)) = (cap[1].parse::<i32>(), cap[2].parse::<u32>())
        {
            hints.fallback_date = last_day_of_month_str(y, m);
        }
        cleaned = YM_RE.replace_all(&cleaned, "").to_string();
    }

    // 4. Leading YY.MM (e.g. "26.11 - November Paystub")
    if let Some(cap) = YYMM_RE.captures(&cleaned) {
        if hints.fallback_date.is_none()
            && let (Ok(yy), Ok(m)) = (cap[1].parse::<i32>(), cap[2].parse::<u32>())
        {
            hints.fallback_date = last_day_of_month_str(2000 + yy, m);
        }
        cleaned = YYMM_RE.replace_all(&cleaned, "").to_string();
    }

    // 5. Standalone 4-digit tax year (e.g. "2025 W2.pdf", "2025 Tax Return.pdf")
    if hints.fallback_date.is_none()
        && let Some(cap) = YEAR_ONLY_RE.captures(&cleaned)
        && let Ok(y) = cap[1].parse::<i32>()
    {
        hints.fallback_date = Some(format!("{y:04}-12-31"));
    }

    // Extract optional 4-digit account suffix (not a year 20xx, not "401k")
    for cap in LAST4_RE.captures_iter(&cleaned) {
        let digits = &cap[1];
        if !digits.starts_with("20") && !digits.starts_with("19") && digits != "1040" {
            hints.last_four = Some(digits.to_string());
            break;
        }
    }

    // Build descriptive account name from the remaining cleaned stem (skip for paystubs, bills, & tax forms)
    if !matches!(
        hints.document_kind.as_deref(),
        Some("paystub" | "bill" | "w2" | "tax_return")
    ) {
        let trimmed = GENERIC_TAIL_RE.replace(&cleaned, "");
        let label = trimmed
            .replace('_', " ")
            .trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '_')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        // Strip trailing separator artifacts like "Samuel M1 Roth IRA -"
        let label = label
            .trim_end_matches(|c: char| c == '-' || c == '–' || c.is_whitespace())
            .trim()
            .to_string();

        // Only treat the filename label as a descriptive account name if it isn't just a generic filler word
        let label_lower = label.to_lowercase();
        let is_generic = label.len() < 3
            || matches!(
                label_lower.as_str(),
                "personal"
                    | "statement"
                    | "mortgage"
                    | "account"
                    | "bank"
                    | "credit"
                    | "card"
                    | "download"
                    | "export"
                    | "transactions"
                    | "activity"
                    | "document"
                    | "file"
                    | "november"
                    | "october"
                    | "september"
                    | "december"
                    | "january"
                    | "february"
                    | "march"
                    | "april"
                    | "may"
                    | "june"
                    | "july"
                    | "august"
            );

        if !is_generic
            && (hints.detected_institution.is_some()
                || hints.suggested_account_type.is_some()
                || label.split_whitespace().count() >= 2)
        {
            hints.suggested_account_name = Some(label);
        }
    }

    hints
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_descriptive_filenames() {
        let h1 = parse_filename_hints("Samuel M1 Roth IRA - November 2026.pdf");
        assert_eq!(h1.suggested_account_name.as_deref(), Some("Samuel M1 Roth IRA"));
        assert_eq!(h1.suggested_account_type.as_deref(), Some("retirement"));
        assert_eq!(h1.detected_institution.as_deref(), Some("M1 Finance"));
        assert_eq!(h1.document_kind.as_deref(), Some("balance_statement"));
        assert_eq!(h1.fallback_date.as_deref(), Some("2026-11-30"));

        let h2 = parse_filename_hints("Samuel Schwab 401k - September 2026.pdf");
        assert_eq!(h2.suggested_account_name.as_deref(), Some("Samuel Schwab 401k"));
        assert_eq!(h2.suggested_account_type.as_deref(), Some("retirement"));
        assert_eq!(h2.detected_institution.as_deref(), Some("Charles Schwab"));
        assert_eq!(h2.fallback_date.as_deref(), Some("2026-09-30"));

        let h3 = parse_filename_hints("Samuel M1 HYSA - October 2026.pdf");
        assert_eq!(h3.suggested_account_name.as_deref(), Some("Samuel M1 HYSA"));
        assert_eq!(h3.suggested_account_type.as_deref(), Some("savings"));
        assert_eq!(h3.detected_institution.as_deref(), Some("M1 Finance"));
        assert_eq!(h3.fallback_date.as_deref(), Some("2026-10-31"));

        let h4 = parse_filename_hints("26.11 - November Paystub.pdf");
        assert_eq!(h4.document_kind.as_deref(), Some("paystub"));
        assert_eq!(h4.fallback_date.as_deref(), Some("2026-11-30"));
        assert_eq!(h4.suggested_account_name, None);

        let h5 = parse_filename_hints("Personal-Statement-2026-11-30.pdf");
        assert_eq!(h5.fallback_date.as_deref(), Some("2026-11-30"));
        assert_eq!(h5.suggested_account_name, None);

        let h6 = parse_filename_hints("Elisabeth Chase Sapphire 4821 - 2026-11.csv");
        assert_eq!(h6.suggested_account_name.as_deref(), Some("Elisabeth Chase Sapphire 4821"));
        assert_eq!(h6.detected_institution.as_deref(), Some("JPMorgan Chase"));
        assert_eq!(h6.suggested_account_type.as_deref(), Some("credit_card"));
        assert_eq!(h6.last_four.as_deref(), Some("4821"));
        assert_eq!(h6.fallback_date.as_deref(), Some("2026-11-30"));

        let h7 = parse_filename_hints("2024_FEDERAL_RETURN_2026-12-15_1797370320216.pdf");
        assert_eq!(h7.document_kind.as_deref(), Some("tax_return"));
        assert_eq!(h7.suggested_account_name, None);
    }
}
