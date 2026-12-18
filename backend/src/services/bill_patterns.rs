//! Recurring bill vendor pattern matching and automatic regex generation.
//!
//! Supports the same 4 match modes as categorization rules (`contains`, `starts_with`, `exact`,
//! `regex`), with case-insensitive matching by default and a deterministic regex generator that
//! builds clean, minimal alternation patterns from user-selected transactions (for example,
//! combining `"Walmart+ Member 11/26 ..."` and `"WMT PLUS Dec 2025 ..."` into
//! `(?i)(?:Walmart\+ Member|WMT PLUS)`).

use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};
use serde::Serialize;

use crate::db::models::RecurringBill;
use crate::error::{AppError, AppResult};
use crate::services::bills_discovery::canonical_bill_key;

pub const VALID_BILL_MATCH_TYPES: &[&str] = &["contains", "starts_with", "exact", "regex"];

/// Normalize and validate a bill vendor match type.
pub fn validate_bill_match_type(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if VALID_BILL_MATCH_TYPES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(AppError::BadRequest(format!(
            "Invalid vendor_match_type '{raw}'. Expected one of: {}",
            VALID_BILL_MATCH_TYPES.join(", ")
        )))
    }
}

/// Compile a recurring-bill regex pattern with case-insensitive matching by default
/// (explicit inline flags such as `(?-i)` still work) and a bounded NFA size limit.
pub fn compile_bill_regex(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
}

/// Validate a `(vendor_match_type, vendor_pattern)` pair for API writes.
pub fn validate_bill_pattern(match_type: &str, pattern: &str) -> AppResult<()> {
    if match_type == "regex" {
        let trimmed = pattern.trim();
        if !trimmed.is_empty() {
            compile_bill_regex(trimmed).map_err(|err| {
                AppError::BadRequest(format!("Invalid merchant regex pattern: {err}"))
            })?;
        }
    }
    Ok(())
}

/// Pattern to store when a bill has no explicit vendor pattern: the bill name, escaped
/// when the bill uses `regex` matching so the name is matched literally.
pub fn default_bill_pattern(match_type: &str, name: &str) -> String {
    let name = name.trim();
    if match_type == "regex" {
        regex::escape(name)
    } else {
        name.to_string()
    }
}

/// Convert an existing literal pattern to an equivalent regex when a bill switches from
/// `contains` / `starts_with` / `exact` to `regex` without supplying a new pattern, so
/// e.g. `Google *fi` keeps matching `GOOGLE *FI` instead of being reinterpreted.
pub fn literal_pattern_to_regex(old_match_type: &str, pattern: &str) -> String {
    let escaped = regex::escape(pattern.trim());
    match old_match_type {
        "starts_with" => format!("^{escaped}"),
        "exact" => format!("^{escaped}$"),
        _ => escaped,
    }
}

/// Compiled vendor matcher for a recurring bill.
#[derive(Debug, Clone)]
pub struct BillVendorMatcher {
    match_type: String,
    pattern: String,
    pattern_lower: String,
    regex: Option<Regex>,
}

impl BillVendorMatcher {
    pub fn new(match_type: &str, pattern: &str) -> Result<Self, String> {
        let trimmed = pattern.trim();
        let mt = match match_type.trim().to_ascii_lowercase().as_str() {
            "starts_with" => "starts_with",
            "exact" => "exact",
            "regex" => "regex",
            _ => "contains",
        };
        let regex = if mt == "regex" && !trimmed.is_empty() {
            Some(compile_bill_regex(trimmed).map_err(|e| e.to_string())?)
        } else {
            None
        };
        Ok(Self {
            match_type: mt.to_string(),
            pattern: trimmed.to_string(),
            pattern_lower: trimmed.to_lowercase(),
            regex,
        })
    }

    /// Build the matcher for a `RecurringBill`. This is the single constructor used by the
    /// status engine, bill discovery and ingestion so they can never disagree.
    ///
    /// Falls back to a `contains` match on `bill.name` when `vendor_pattern` is empty, and
    /// returns `None` if there is nothing to match on or the regex is invalid.
    pub fn from_bill(bill: &RecurringBill) -> Option<Self> {
        let pat = bill.vendor_pattern.trim();
        if !pat.is_empty() {
            Self::new(&bill.vendor_match_type, pat).ok()
        } else {
            let name = bill.name.trim();
            if name.is_empty() {
                None
            } else {
                Self::new("contains", name).ok()
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pattern.is_empty()
    }

    pub fn matches(&self, merchant: &str, raw_description: &str) -> bool {
        if self.pattern.is_empty() {
            return false;
        }
        for target in [merchant, raw_description] {
            let trimmed = target.trim();
            if trimmed.is_empty() {
                continue;
            }
            let hit = match self.match_type.as_str() {
                "contains" => trimmed.to_lowercase().contains(&self.pattern_lower),
                "starts_with" => trimmed.to_lowercase().starts_with(&self.pattern_lower),
                "exact" => trimmed.eq_ignore_ascii_case(&self.pattern),
                "regex" => self.regex.as_ref().is_some_and(|re| re.is_match(trimmed)),
                _ => false,
            };
            if hit {
                return true;
            }
        }
        false
    }
}

/// Pick the recurring bill a parsed bill document (e.g. a utility PDF) belongs to.
///
/// - A bill whose matcher matches the parsed vendor wins; the longest (most specific)
///   pattern beats shorter ones.
/// - Otherwise a short parsed vendor may match a longer `contains` pattern (vendor `CUB`
///   on pattern `CUB Electric`), but only as a whole word of at least 3 characters, so
///   `AT` no longer matches `WATER DEPT`.
/// - Equally good matches on different bills are ambiguous and return `None`, leaving the
///   choice to the review pane instead of depending on row order.
pub fn best_bill_match_for_vendor<'a>(vendor: &str, bills: &'a [RecurringBill]) -> Option<&'a str> {
    let vendor = vendor.trim();
    if vendor.is_empty() {
        return None;
    }
    let reverse_re = (vendor.chars().count() >= 3)
        .then(|| compile_bill_regex(&format!(r"\b{}\b", regex::escape(vendor))).ok())
        .flatten();

    let mut best: Option<((u8, usize), &RecurringBill)> = None;
    let mut ambiguous = false;
    for bill in bills {
        let Some(matcher) = BillVendorMatcher::from_bill(bill) else {
            continue;
        };
        let score = if matcher.matches(vendor, "") {
            (2, matcher.pattern.chars().count())
        } else if matcher.match_type == "contains"
            && reverse_re.as_ref().is_some_and(|re| re.is_match(&matcher.pattern))
        {
            (1, vendor.chars().count())
        } else {
            continue;
        };
        match best {
            Some((top, _)) if score < top => {}
            Some((top, _)) if score == top => ambiguous = true,
            _ => {
                best = Some((score, bill));
                ambiguous = false;
            }
        }
    }
    if ambiguous {
        None
    } else {
        best.map(|(_, b)| b.id.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct PatternSourceTx {
    pub merchant: String,
    pub raw_description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeneratedBillPattern {
    pub pattern: String,
    pub match_type: String,
    pub branches: Vec<String>,
}

static LEADING_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:ach:|web\s+branch:|pos:|debit:|gglpay\s+|apf\*|sq\s*\*|tst\*|sp\s+|bt\*)")
        .unwrap()
});
static NOISE_BOUNDARY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:https?://\S+|www\.\S+|\S+\.(?:com|net|org|io|co|gov)(?:/\S*)?|\b1?[-.\s]?\(?\d{3}\)?[-.\s]\d{3}[-.\s]?\d{4}\b|\b\d{1,2}/\d{2}(?:/\d{2,4})?\b|\b20\d{2}-\d{2}-\d{2}\b|\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|sept|oct|nov|dec)[a-z]*\s+20\d{2}\b|[#*]\d{2,}|\b\d{4,}\b)",
    )
    .unwrap()
});
static TRAILING_STATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+(?:al|ak|az|ar|ca|co|ct|de|fl|ga|hi|id|il|in|ia|ks|ky|la|me|md|ma|mi|mn|ms|mo|mt|ne|nv|nh|nj|nm|ny|nc|nd|oh|ok|or|pa|ri|sc|sd|tn|tx|ut|vt|va|wa|wv|wi|wy|dc)$")
        .unwrap()
});

fn is_rotating_code(tok: &str) -> bool {
    let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if clean.len() < 5 || clean.eq_ignore_ascii_case("401k") {
        return false;
    }
    let has_alpha = clean.chars().any(|c| c.is_ascii_alphabetic());
    let has_digit = clean.chars().any(|c| c.is_ascii_digit());
    has_alpha && has_digit
}

/// Strip bank prefixes and trailing variable noise (dates, invoice numbers, rotating codes,
/// URLs, phone numbers, US state suffixes) while preserving literal merchant text.
fn strip_variable_suffix(raw: &str) -> String {
    let stripped = LEADING_PREFIX_RE.replace(raw.trim(), "").trim().to_string();
    if stripped.is_empty() {
        return String::new();
    }

    // Find earliest noise boundary (date, long number, URL, phone, #/* digits)
    let mut cut = stripped.len();
    if let Some(m) = NOISE_BOUNDARY_RE.find(&stripped)
        && m.start() >= 2
    {
        cut = cut.min(m.start());
    }

    // Also stop before the first rotating alphanumeric code (e.g. "4xdsj6", "2vv6n2")
    let mut offset = 0usize;
    for tok in stripped.split_whitespace() {
        if let Some(rel) = stripped[offset..].find(tok) {
            let pos = offset + rel;
            if pos >= 2 && is_rotating_code(tok) {
                cut = cut.min(pos);
                break;
            }
            offset = pos + tok.len();
        }
    }

    let mut core = stripped[..cut]
        .trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, '-' | '*' | '_' | ',' | '/' | '\\' | '#' | ':' | '.')
        })
        .trim()
        .to_string();

    // Strip trailing US state abbreviation when multiple tokens remain
    if core.split_whitespace().count() >= 2 {
        core = TRAILING_STATE_RE.replace(&core, "").trim().to_string();
    }

    if core.len() >= 2 {
        core
    } else {
        stripped
    }
}

/// Extract the original-cased substring of `haystack` matching `needle_lower` case-insensitively.
fn extract_original_cased_substring(haystack: &str, needle_lower: &str) -> Option<String> {
    if needle_lower.is_empty() {
        return None;
    }
    let h_chars: Vec<(usize, char)> = haystack.char_indices().collect();
    let n_chars: Vec<char> = needle_lower.chars().collect();
    if n_chars.is_empty() || n_chars.len() > h_chars.len() {
        return None;
    }
    for start in 0..=(h_chars.len() - n_chars.len()) {
        let ok = n_chars.iter().enumerate().all(|(i, nc)| {
            h_chars[start + i]
                .1
                .to_lowercase()
                .eq(nc.to_lowercase())
        });
        if ok {
            let byte_start = h_chars[start].0;
            let byte_end = if start + n_chars.len() < h_chars.len() {
                h_chars[start + n_chars.len()].0
            } else {
                haystack.len()
            };
            return Some(haystack[byte_start..byte_end].to_string());
        }
    }
    None
}

fn longest_common_ci_prefix(strings: &[String]) -> String {
    let Some(first) = strings.first() else {
        return String::new();
    };
    let first_chars: Vec<char> = first.chars().collect();
    let mut prefix_len = first_chars.len();
    for s in strings.iter().skip(1) {
        let common = first_chars
            .iter()
            .zip(s.chars())
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count();
        prefix_len = prefix_len.min(common);
    }
    let mut out: String = first_chars.iter().take(prefix_len).collect();
    // If prefix stopped mid-word right before an alphanumeric char in the first string, back up to last space
    if prefix_len < first_chars.len()
        && first_chars[prefix_len].is_ascii_alphanumeric()
        && let Some(last_sp) = out.rfind(' ')
        && last_sp >= 2
    {
        out.truncate(last_sp);
    }
    out.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '-' | '_' | ',' | '/' | '\\' | '#' | ':' | '.')
    })
    .trim()
    .to_string()
}

fn branch_matches_all(branch_regex: &str, txs: &[&PatternSourceTx]) -> bool {
    let Ok(re) = compile_bill_regex(branch_regex) else {
        return false;
    };
    txs.iter()
        .all(|t| re.is_match(&t.merchant) || re.is_match(&t.raw_description))
}

fn format_branches(branches: &[String]) -> String {
    match branches.len() {
        0 => String::new(),
        1 => format!("(?i){}", branches[0]),
        _ => format!("(?i)(?:{})", branches.join("|")),
    }
}

fn derive_cluster_branches(cluster: &[&PatternSourceTx], canonical_key: &str) -> Vec<String> {
    if cluster.is_empty() {
        return Vec::new();
    }

    // 1. Direct literal substring matching the canonical key (preserves original casing, e.g. "Walmart+ Member", "WMT PLUS")
    if canonical_key.len() >= 2 {
        let original = cluster
            .iter()
            .find_map(|t| {
                extract_original_cased_substring(&t.merchant, canonical_key)
                    .or_else(|| extract_original_cased_substring(&t.raw_description, canonical_key))
            })
            .unwrap_or_else(|| canonical_key.to_string());
        let escaped = regex::escape(&original);
        if branch_matches_all(&escaped, cluster) {
            return vec![escaped];
        }
    }

    // 2. Cleaned literal prefix (handles punctuation like "Google *fi" or "Patreon* Membership")
    let cleaned: Vec<String> = cluster
        .iter()
        .map(|t| {
            let m = strip_variable_suffix(&t.merchant);
            if !m.is_empty() {
                m
            } else {
                strip_variable_suffix(&t.raw_description)
            }
        })
        .filter(|s| !s.is_empty())
        .collect();

    if !cleaned.is_empty() {
        let prefix = if cleaned.len() == 1 {
            cleaned[0].clone()
        } else {
            longest_common_ci_prefix(&cleaned)
        };
        if prefix.len() >= 2 {
            let escaped = regex::escape(&prefix);
            if branch_matches_all(&escaped, cluster) {
                return vec![escaped];
            }
        }
    }

    // 3. Punctuation-flexible canonical token sequence (e.g. "Google *fi" + "Google Fi" -> "google\W+fi")
    let tokens: Vec<&str> = canonical_key.split_whitespace().collect();
    if tokens.len() >= 2 {
        let flex = tokens
            .iter()
            .map(|t| regex::escape(t))
            .collect::<Vec<_>>()
            .join(r"\W+");
        if branch_matches_all(&flex, cluster) {
            return vec![flex];
        }
    }

    // 4. Fallback: one escaped branch per distinct cleaned merchant string in the cluster
    let mut out = Vec::new();
    for s in cleaned {
        let escaped = regex::escape(&s);
        if !escaped.is_empty()
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&escaped))
        {
            out.push(escaped);
        }
    }
    if out.is_empty() {
        for tx in cluster {
            let raw = if !tx.merchant.trim().is_empty() {
                tx.merchant.trim()
            } else {
                tx.raw_description.trim()
            };
            let escaped = regex::escape(raw);
            if !escaped.is_empty()
                && !out
                    .iter()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(&escaped))
            {
                out.push(escaped);
            }
        }
    }
    out
}

/// Generate a clean, minimal case-insensitive regex matching all selected transactions.
pub fn generate_regex_from_transactions(selected: &[PatternSourceTx]) -> GeneratedBillPattern {
    if selected.is_empty() {
        return GeneratedBillPattern {
            pattern: String::new(),
            match_type: "regex".to_string(),
            branches: Vec::new(),
        };
    }

    // Group selected transactions by canonical merchant key, preserving first-seen order
    let mut clusters: Vec<(String, Vec<&PatternSourceTx>)> = Vec::new();
    for tx in selected {
        let mut key = canonical_bill_key(&tx.merchant);
        if key.is_empty() {
            key = canonical_bill_key(&tx.raw_description);
        }
        if key.is_empty() {
            let fallback_src = if !tx.merchant.trim().is_empty() {
                tx.merchant.trim()
            } else {
                tx.raw_description.trim()
            };
            key = fallback_src
                .to_lowercase()
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ");
        }
        if let Some((_, items)) = clusters.iter_mut().find(|(k, _)| *k == key) {
            items.push(tx);
        } else {
            clusters.push((key, vec![tx]));
        }
    }

    let mut branches: Vec<String> = Vec::new();
    for (key, cluster) in &clusters {
        for b in derive_cluster_branches(cluster, key) {
            if !b.is_empty()
                && !branches
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&b))
            {
                branches.push(b);
            }
        }
    }

    // Prune redundant branches: if removing a longer branch still leaves the remaining branches
    // matching 100% of selected transactions (e.g. `Spotify USA` when `Spotify` is also present),
    // drop the redundant longer branch to keep the regex minimal without broadening it.
    let all_refs: Vec<&PatternSourceTx> = selected.iter().collect();
    if branches.len() > 1 {
        let mut order: Vec<usize> = (0..branches.len()).collect();
        order.sort_by(|&a, &b| branches[b].len().cmp(&branches[a].len()));
        let mut keep = vec![true; branches.len()];
        for idx in order {
            let kept_count = keep.iter().filter(|&&k| k).count();
            if kept_count <= 1 {
                break;
            }
            let candidate_branches: Vec<String> = branches
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != idx && keep[*i])
                .map(|(_, b)| b.clone())
                .collect();
            let candidate_pattern = format_branches(&candidate_branches);
            if branch_matches_all(&candidate_pattern, &all_refs) {
                keep[idx] = false;
            }
        }
        branches = branches
            .into_iter()
            .enumerate()
            .filter(|(i, _)| keep[*i])
            .map(|(_, b)| b)
            .collect();
    }

    let pattern = format_branches(&branches);
    GeneratedBillPattern {
        pattern,
        match_type: "regex".to_string(),
        branches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(merchant: &str, raw: &str) -> PatternSourceTx {
        PatternSourceTx {
            merchant: merchant.to_string(),
            raw_description: raw.to_string(),
        }
    }

    #[test]
    fn generates_clean_alternation_for_walmart_plus_and_wmt_plus() {
        let selected = vec![
            tx(
                "Walmart+ Member 11/26 02737 8009666546 AR",
                "Walmart+ Member 11/26 02737 8009666546 AR",
            ),
            tx(
                "WMT PLUS Dec 2025 02737 8009666546 AR",
                "WMT PLUS Dec 2025 02737 8009666546 AR",
            ),
        ];
        let generated = generate_regex_from_transactions(&selected);
        assert_eq!(generated.match_type, "regex");
        assert_eq!(generated.pattern, r"(?i)(?:Walmart\+ Member|WMT PLUS)");

        let matcher = BillVendorMatcher::new("regex", &generated.pattern).unwrap();
        // Matches all variants across months/cities/casing
        assert!(matcher.matches(
            "Walmart+ Member 08/26 Bentonville AR",
            "WALMART+ MEMBER 08/26 BENTONVILLE AR"
        ));
        assert!(matcher.matches(
            "Wmt Plus Jan 2026 Walmart.com AR",
            "WMT PLUS JAN 2026 WALMART.COM AR"
        ));
        assert!(matcher.matches(
            "WMT PLUS Nov 2025 02737 8009666546 AR",
            "WMT PLUS Nov 2025 02737 8009666546 AR"
        ));
        // Does NOT falsely match ordinary Walmart.com orders or card credits
        assert!(!matcher.matches("Walmart.com Bentonville AR", "WALMART.COM BENTONVILLE AR"));
        assert!(!matcher.matches("Walmart.com 800-925-6278 AR", "WALMART.COM 800-925-6278 AR"));
        assert!(!matcher.matches("Platinum Walmart+ Credit", "Platinum Walmart+ Credit"));
    }

    #[test]
    fn generates_clean_regex_for_rotating_codes_and_special_chars() {
        let google_fi = generate_regex_from_transactions(&[
            tx(
                "Google *fi 4xdsj6 G.co/helppay# CA",
                "GOOGLE *FI 4XDSJ6 G.CO/HELPPAY# CA",
            ),
            tx(
                "Google *fi 2vv6n2 G.co/helppay# CA",
                "GOOGLE *FI 2VV6N2 G.CO/HELPPAY# CA",
            ),
        ]);
        assert_eq!(google_fi.pattern, r"(?i)Google \*fi");
        let m = BillVendorMatcher::new("regex", &google_fi.pattern).unwrap();
        assert!(m.matches("Google *fi Nblc3v G.co/helppay# CA", ""));
        assert!(!m.matches("Google Storage", ""));

        let patreon = generate_regex_from_transactions(&[tx(
            "Patreon* Membership 523885 San Francisco CA",
            "PATREON* MEMBERSHIP 523885 SAN FRANCISCO CA",
        )]);
        assert_eq!(patreon.pattern, r"(?i)Patreon\* Membership");
        let pm = BillVendorMatcher::new("regex", &patreon.pattern).unwrap();
        assert!(pm.matches("Patreon* Membership 999999 San Francisco CA", ""));
    }

    #[test]
    fn prunes_redundant_specific_branch_when_shorter_branch_covers_all() {
        let generated = generate_regex_from_transactions(&[
            tx("Spotify USA 8001234567 NY", "SPOTIFY USA 8001234567 NY"),
            tx("SPOTIFY P123456789 NEW YORK NY", "SPOTIFY P123456789 NEW YORK NY"),
        ]);
        assert_eq!(generated.branches.len(), 1);
        let m = BillVendorMatcher::new("regex", &generated.pattern).unwrap();
        assert!(m.matches("Spotify USA 8001234567 NY", ""));
        assert!(m.matches("SPOTIFY P123456789 NEW YORK NY", ""));
    }

    fn rb(id: &str, name: &str, match_type: &str, pattern: &str) -> RecurringBill {
        RecurringBill {
            id: id.into(),
            name: name.into(),
            vendor_pattern: pattern.into(),
            vendor_match_type: match_type.into(),
            category_id: None,
            account_id: None,
            expected_amount_cents: 0,
            offset_cents: 0,
            offset_pattern: String::new(),
            offset_label: String::new(),
            frequency: "monthly".into(),
            due_day: 1,
            autopay: 0,
            is_active: 1,
            notes: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
            anchor_date: None,
        }
    }

    #[test]
    fn staged_bill_matching_prefers_specific_and_rejects_substring_noise() {
        let bills = vec![
            rb("water", "Water", "contains", "WATER DEPT"),
            rb("cub-e", "CUB Electric", "contains", "CUB Electric"),
            rb("att", "AT&T", "exact", "AT&T Wireless"),
        ];
        // "AT" used to match "WATER DEPT" via reverse substring containment.
        assert_eq!(best_bill_match_for_vendor("AT", &bills), None);
        // Reverse containment never applies to exact/starts_with patterns.
        assert_eq!(best_bill_match_for_vendor("AT&T", &bills), None);
        // Whole-word reverse match still works for short vendor names.
        assert_eq!(best_bill_match_for_vendor("CUB", &bills), Some("cub-e"));
        assert_eq!(best_bill_match_for_vendor("Springfield Water Dept", &bills), Some("water"));

        // The most specific forward match wins regardless of row order.
        let bills = vec![
            rb("generic", "Comcast", "contains", "Comcast"),
            rb("specific", "Comcast Business", "contains", "Comcast Business"),
        ];
        assert_eq!(best_bill_match_for_vendor("COMCAST BUSINESS CLASS", &bills), Some("specific"));

        // Equally good matches on different bills are ambiguous.
        let bills = vec![
            rb("cub-e", "CUB Electric", "contains", "CUB Electric"),
            rb("cub-f", "CUB Fiber", "contains", "CUB Fiber"),
        ];
        assert_eq!(best_bill_match_for_vendor("CUB", &bills), None);
    }

    #[test]
    fn literal_to_regex_conversion_preserves_match_semantics() {
        let cases = [
            ("contains", "Google *fi", "GOOGLE *FI NBLC3V", "Google Fi"),
            ("starts_with", "walmart+", "Walmart+ Member", "Platinum Walmart+ Credit"),
            ("exact", "Peacock", "peacock", "Peacock TV"),
        ];
        for (old_type, pat, hit, miss) in cases {
            let literal = BillVendorMatcher::new(old_type, pat).unwrap();
            let converted =
                BillVendorMatcher::new("regex", &literal_pattern_to_regex(old_type, pat)).unwrap();
            for text in [hit, miss] {
                assert_eq!(
                    literal.matches(text, ""),
                    converted.matches(text, ""),
                    "{old_type} {pat:?} vs {text:?}"
                );
            }
            assert!(converted.matches(hit, ""));
        }
        assert_eq!(default_bill_pattern("regex", " AT&T (Fiber) "), r"AT\&T \(Fiber\)");
        assert_eq!(default_bill_pattern("contains", " AT&T (Fiber) "), "AT&T (Fiber)");
    }

    #[test]
    fn bill_vendor_matcher_handles_all_four_match_types() {
        // Contains preserves literal + and *
        let contains = BillVendorMatcher::new("contains", "Google *fi").unwrap();
        assert!(contains.matches("Google *fi 4xdsj6", ""));
        assert!(!contains.matches("Google Fi", ""));

        let starts = BillVendorMatcher::new("starts_with", "walmart+").unwrap();
        assert!(starts.matches("Walmart+ Member 11/26", ""));
        assert!(!starts.matches("Platinum Walmart+ Credit", ""));

        let exact = BillVendorMatcher::new("exact", "Peacock").unwrap();
        assert!(exact.matches("peacock", ""));
        assert!(!exact.matches("Peacock TV", ""));

        // Regex is case-insensitive even without (?i)
        let regex_no_flag = BillVendorMatcher::new("regex", r"walmart\+ member|wmt plus").unwrap();
        assert!(regex_no_flag.matches("WMT PLUS DEC 2025", ""));
        assert!(regex_no_flag.matches("Walmart+ Member 11/26", ""));
        assert!(!regex_no_flag.matches("Walmart.com", ""));

        // Invalid regex returns Err
        assert!(BillVendorMatcher::new("regex", "[unclosed").is_err());
    }
}
