use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use sqlx::SqlitePool;

use crate::error::AppResult;

/// Clean up noisy card statement merchant strings deterministically.
pub fn normalize_merchant_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Unknown Merchant".to_string();
    }

    // Strip common prefixes like "POS DEBIT ", "ACH DEBIT ", "TST* ", "SQ *", "PP*"
    let cleaned = trimmed
        .trim_start_matches("POS DEBIT ")
        .trim_start_matches("ACH DEBIT ")
        .trim_start_matches("ACH CREDIT ")
        .trim_start_matches("DEBIT CARD PURCHASE ")
        .trim_start_matches("TST* ")
        .trim_start_matches("TST*")
        .trim_start_matches("SQ *")
        .trim_start_matches("PP*")
        .trim_start_matches("SP ");

    // Collapse multiple spaces
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");

    // Convert ALL CAPS strings to clean Title Case while preserving short acronyms
    if collapsed.chars().any(|c| c.is_ascii_alphabetic())
        && !collapsed.chars().any(|c| c.is_ascii_lowercase())
    {
        collapsed
            .split(' ')
            .map(|word| {
                if word.len() <= 2 && word.chars().all(|c| c.is_ascii_alphabetic()) {
                    word.to_string()
                } else {
                    let mut chars = word.chars();
                    match chars.next() {
                        None => String::new(),
                        Some(first) => {
                            let rest: String = chars.map(|c| c.to_ascii_lowercase()).collect();
                            format!("{}{}", first.to_ascii_uppercase(), rest)
                        }
                    }
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        collapsed
    }
}

/// Pure-Rust Tier 2 Learned Merchant Memory & Token-Similarity Classifier.
/// Trained instantaneously from the user's already-categorized ledger transactions (zero extra RAM).
#[derive(Debug, Default)]
pub struct MerchantMemory {
    /// normalized_merchant -> (category_id, is_transfer, count)
    exact: HashMap<String, (String, bool, usize)>,
    /// Pre-tokenized historical entries: (tokens, category_id, is_transfer, weight)
    token_entries: Vec<(HashSet<String>, String, bool, usize)>,
}

#[derive(Debug, Clone)]
pub struct LearnedMatch {
    pub category_id: String,
    pub is_transfer: bool,
    pub source: &'static str, // "exact_history" | "token_similarity"
}

const NOISE_TOKENS: &[&str] = &[
    "ach", "pos", "debit", "credit", "card", "purchase", "payment", "pmt", "pay", "web",
    "branch", "online", "mobile", "inc", "llc", "corp", "the", "and", "for", "from", "with",
    "store", "shop", "market", "usa", "com", "net", "org", "www", "bill", "autopay", "check",
    "deposit", "withdrawal", "fee", "charge",
];

static STORE_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:#\s*\d+|\bxx[- ]?\d+\b|\b\d{4,}\b).*$").unwrap()
});

static MERCHANT_KEY_STRIP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:#\s*\d+|\bxx[- ]?\d+\b|\b\d{3,}\b|[*_/\\|:,.;()\-]+)").unwrap()
});

/// Strip store numbers + trailing city/state suffixes (e.g. `#2231 SPRINGFIELD TN`), masked account
/// suffixes (`XX-7702`), common debit/ACH prefixes, and punctuation -> clean merchant key.
pub fn merchant_memory_key(text: &str) -> String {
    let lower = text.trim().to_lowercase();
    let without_prefix = lower
        .trim_start_matches("pos debit ")
        .trim_start_matches("ach debit ")
        .trim_start_matches("ach credit ")
        .trim_start_matches("debit card purchase ")
        .trim_start_matches("tst* ")
        .trim_start_matches("tst*")
        .trim_start_matches("sq *")
        .trim_start_matches("pp*")
        .trim_start_matches("sp ");

    let truncated = if let Some(m) = STORE_SUFFIX_RE.find(without_prefix) {
        let prefix = without_prefix[..m.start()].trim();
        let alpha_count = prefix.chars().filter(|c| c.is_ascii_alphabetic()).count();
        if alpha_count >= 3 {
            prefix
        } else {
            without_prefix
        }
    } else {
        without_prefix
    };

    let stripped = MERCHANT_KEY_STRIP_RE.replace_all(truncated, " ");
    stripped
        .split_whitespace()
        .filter(|w| !matches!(*w, "ach" | "pos" | "debit" | "web" | "branch"))
        .collect::<Vec<_>>()
        .join(" ")
}

const GENERIC_MERCHANT_KEYS: &[&str] = &[
    "check",
    "payment",
    "purchase",
    "debit",
    "credit",
    "transfer",
    "deposit",
    "withdrawal",
    "atm",
    "unknown",
    "unknown merchant",
    "online payment",
    "pos purchase",
];

/// Returns true when a candidate transaction represents the same logical merchant as `target_key`
/// (e.g., `Costco Gas #2231 Springfield TN` matches `Costco Gas #0817 Shelbyville TN`, without matching
/// `Costco Whse #2231`).
pub fn merchants_match_for_propagation(
    target_key: &str,
    candidate_merchant: &str,
    candidate_raw_desc: &str,
) -> bool {
    if target_key.len() < 3 || GENERIC_MERCHANT_KEYS.contains(&target_key) {
        return false;
    }
    let multi_word = target_key.contains(' ');
    let prefix_space = format!("{target_key} ");

    for candidate in [candidate_merchant, candidate_raw_desc] {
        let ck = merchant_memory_key(candidate);
        if ck.is_empty() {
            continue;
        }
        if ck == target_key {
            return true;
        }
        if multi_word && ck.starts_with(&prefix_space) {
            return true;
        }
    }
    false
}

fn tokenize_for_similarity(text: &str) -> HashSet<String> {
    let key = merchant_memory_key(text);
    key.split_whitespace()
        .filter(|w| w.len() >= 3 && !NOISE_TOKENS.contains(w))
        .map(ToString::to_string)
        .collect()
}

impl MerchantMemory {
    /// Build memory from `(merchant, raw_description, category_id, is_transfer)` historical rows.
    pub fn from_history(rows: &[(String, String, String, bool)]) -> Self {
        // Vote counts per normalized merchant key -> category_id -> (total, transfer_votes)
        type CategoryVotes = HashMap<String, (usize, usize)>;
        let mut exact_votes: HashMap<String, CategoryVotes> = HashMap::new();
        let mut token_votes: HashMap<String, (HashSet<String>, CategoryVotes)> = HashMap::new();

        for (merchant, raw_desc, cat_id, is_transfer) in rows {
            for candidate in [merchant.as_str(), raw_desc.as_str()] {
                let key = merchant_memory_key(candidate);
                if key.len() < 3 {
                    continue;
                }
                let entry = exact_votes
                    .entry(key.clone())
                    .or_default()
                    .entry(cat_id.clone())
                    .or_insert((0, 0));
                entry.0 += 1;
                if *is_transfer {
                    entry.1 += 1;
                }

                let toks = tokenize_for_similarity(candidate);
                if !toks.is_empty() {
                    let t_entry = token_votes
                        .entry(key)
                        .or_insert_with(|| (toks, HashMap::new()));
                    let vote = t_entry.1.entry(cat_id.clone()).or_insert((0, 0));
                    vote.0 += 1;
                    if *is_transfer {
                        vote.1 += 1;
                    }
                }
            }
        }

        let mut exact = HashMap::new();
        for (key, cats) in exact_votes {
            if let Some((best_cat, (cnt, xfer_cnt))) =
                cats.into_iter().max_by_key(|(_, (c, _))| *c)
            {
                exact.insert(key, (best_cat, xfer_cnt * 2 >= cnt, cnt));
            }
        }

        let mut token_entries = Vec::new();
        for (_, (toks, cats)) in token_votes {
            if let Some((best_cat, (cnt, xfer_cnt))) =
                cats.into_iter().max_by_key(|(_, (c, _))| *c)
            {
                token_entries.push((toks, best_cat, xfer_cnt * 2 >= cnt, cnt));
            }
        }

        Self {
            exact,
            token_entries,
        }
    }

    /// Train directly from categorized transactions in SQLite.
    pub async fn train_from_db(pool: &SqlitePool) -> AppResult<Self> {
        let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
            r#"
            SELECT t.merchant, t.raw_description, t.category_id, t.is_transfer
            FROM transactions t
            JOIN categories c ON c.id = t.category_id
            WHERE t.category_id IS NOT NULL
              AND c.name != 'Uncategorized'
            ORDER BY t.tx_date DESC
            LIMIT 5000
            "#,
        )
        .fetch_all(pool)
        .await?;

        let converted: Vec<(String, String, String, bool)> = rows
            .into_iter()
            .map(|(m, r, c, tr)| (m, r, c, tr != 0))
            .collect();

        Ok(Self::from_history(&converted))
    }

    pub fn predict(&self, merchant: &str, raw_description: &str) -> Option<LearnedMatch> {
        // 1. Exact normalized merchant key match
        for candidate in [merchant, raw_description] {
            let key = merchant_memory_key(candidate);
            if let Some((cat_id, is_xfer, _)) = self.exact.get(&key) {
                return Some(LearnedMatch {
                    category_id: cat_id.clone(),
                    is_transfer: *is_xfer,
                    source: "exact_history",
                });
            }
        }

        // 2. High-confidence token similarity (Jaccard + shared token count)
        let mut query_tokens = tokenize_for_similarity(merchant);
        query_tokens.extend(tokenize_for_similarity(raw_description));
        if query_tokens.is_empty() {
            return None;
        }

        let mut best: Option<(f64, &str, bool)> = None;
        for (hist_tokens, cat_id, is_xfer, weight) in &self.token_entries {
            let shared = query_tokens.intersection(hist_tokens).count();
            if shared == 0 {
                continue;
            }
            let union = query_tokens.union(hist_tokens).count();
            let jaccard = shared as f64 / union as f64;
            let containment = shared as f64 / hist_tokens.len().min(query_tokens.len()) as f64;

            // Require strong evidence: either >= 2 matching distinctive tokens, or >= 0.65 Jaccard on a distinctive word (>=5 chars)
            let strong_single = shared == 1
                && jaccard >= 0.65
                && query_tokens
                    .intersection(hist_tokens)
                    .any(|t| t.len() >= 5);
            if shared >= 2 || strong_single || (containment >= 0.75 && jaccard >= 0.5) {
                let score = jaccard * 0.6 + containment * 0.4 + ((*weight).min(5) as f64 * 0.02);
                if best.is_none_or(|(bs, _, _)| score > bs) {
                    best = Some((score, cat_id.as_str(), *is_xfer));
                }
            }
        }

        best.map(|(_, cat_id, is_xfer)| LearnedMatch {
            category_id: cat_id.to_string(),
            is_transfer: is_xfer,
            source: "token_similarity",
        })
    }
}


/// Train MerchantMemory from categorized transactions INCLUDING user-written purchase notes!
pub async fn train_memory_with_notes(pool: &SqlitePool) -> AppResult<MerchantMemory> {
    let rows: Vec<(String, String, String, String, i64)> = sqlx::query_as(
        r#"
        SELECT t.merchant, t.raw_description, t.notes, t.category_id, t.is_transfer
        FROM transactions t
        JOIN categories c ON c.id = t.category_id
        WHERE t.category_id IS NOT NULL
          AND c.name != 'Uncategorized'
        ORDER BY t.tx_date DESC
        LIMIT 5000
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut converted: Vec<(String, String, String, bool)> = Vec::with_capacity(rows.len() * 2);
    for (merchant, raw_desc, notes, cat_id, tr) in rows {
        let is_xfer = tr != 0;
        converted.push((merchant, raw_desc, cat_id.clone(), is_xfer));
        if notes.trim().len() >= 3 {
            converted.push((notes.clone(), notes, cat_id, is_xfer));
        }
    }

    Ok(MerchantMemory::from_history(&converted))
}

