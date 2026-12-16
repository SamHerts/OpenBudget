use std::sync::LazyLock;

use regex::Regex;

static SSN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{3}[-\s]\d{2}[-\s]\d{4}\b").unwrap());
static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b").unwrap());
static PHONE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\+?1[-.\s]?)?\(?\d{3}\)?[-.\s]\d{3}[-.\s]\d{4}\b").unwrap()
});
static CARD_NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:\d{4}[-\s]){3}\d{4}\b").unwrap());
static LONG_DIGITS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{6,}\b").unwrap());

/// Scrubs potential PII patterns (SSNs, emails, phone numbers, card/account/routing numbers)
/// from free-text fields before sending structured financial data to an LLM.
pub fn sanitize_text_pii(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let s1 = SSN_RE.replace_all(trimmed, "[REDACTED-SSN]");
    let s2 = EMAIL_RE.replace_all(&s1, "[REDACTED-EMAIL]");
    let s3 = CARD_NUMBER_RE.replace_all(&s2, "[REDACTED-CARD]");
    let s4 = PHONE_RE.replace_all(&s3, "[REDACTED-PHONE]");
    let s5 = LONG_DIGITS_RE.replace_all(&s4, "[REDACTED-NUM]");
    let cleaned = s5.trim();
    if cleaned.chars().count() > 140 {
        let mut trunc: String = cleaned.chars().take(137).collect();
        trunc.push_str("...");
        trunc
    } else {
        cleaned.to_string()
    }
}

/// Converts integer cents into a 2-decimal dollar f64 for clear LLM readability.
pub fn cents_to_dollars(cents: i64) -> f64 {
    cents as f64 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_text_pii_redacts_sensitive_tokens() {
        assert_eq!(
            sanitize_text_pii("SSN 123-45-6789 paid by john.doe@example.com"),
            "SSN [REDACTED-SSN] paid by [REDACTED-EMAIL]"
        );
        assert_eq!(
            sanitize_text_pii("Card 4111-2222-3333-4444 acct 9876543210"),
            "Card [REDACTED-CARD] acct [REDACTED-NUM]"
        );
        assert_eq!(
            sanitize_text_pii("Call (555) 234-5678 re Costco Gas #1115"),
            "Call [REDACTED-PHONE] re Costco Gas #1115"
        );
        // Preserves short store numbers and years
        assert_eq!(
            sanitize_text_pii("COSTCO GAS #1115 2026"),
            "COSTCO GAS #1115 2026"
        );
    }

    #[test]
    fn test_cents_to_dollars() {
        assert_eq!(cents_to_dollars(12345), 123.45);
        assert_eq!(cents_to_dollars(-99), -0.99);
        assert_eq!(cents_to_dollars(0), 0.0);
    }
}
