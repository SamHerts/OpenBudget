use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::parsers::{
    compute_tx_dedup_hash, parse_date_flexible, parse_money_cents, ParsedDocument,
    StagedTransaction,
};
use crate::rules::normalize_merchant_name;

static LEDGERBAL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<LEDGERBAL>(.*?)</LEDGERBAL>").unwrap());
static STMTTRN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<STMTTRN>(.*?)</STMTTRN>").unwrap());

static TAG_ORG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<ORG>\s*([^<\r\n]+)").unwrap());
static TAG_ACCTID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<ACCTID>\s*([^<\r\n]+)").unwrap());
static TAG_BALAMT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<BALAMT>\s*([^<\r\n]+)").unwrap());
static TAG_DTASOF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<DTASOF>\s*([^<\r\n]+)").unwrap());
static TAG_DTPOSTED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<DTPOSTED>\s*([^<\r\n]+)").unwrap());
static TAG_TRNAMT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<TRNAMT>\s*([^<\r\n]+)").unwrap());
static TAG_NAME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<NAME>\s*([^<\r\n]+)").unwrap());
static TAG_MEMO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<MEMO>\s*([^<\r\n]+)").unwrap());
static TAG_FITID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<FITID>\s*([^<\r\n]+)").unwrap());

fn extract_tag(block: &str, re: &Regex) -> Option<String> {
    re.captures(block)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Deterministic OFX / QFX parser supporting both SGML (OFX 1.x) and XML (OFX 2.x).
pub fn parse_ofx(content: &str) -> ParsedDocument {
    let mut doc = ParsedDocument {
        document_kind: "statement".to_string(),
        parser_used: "OFX/QFX Deterministic Parser".to_string(),
        ..Default::default()
    };

    if let Some(org) = extract_tag(content, &TAG_ORG_RE) {
        doc.detected_institution = Some(org);
    }

    if let Some(acct_id) = extract_tag(content, &TAG_ACCTID_RE) {
        let digits: String = acct_id.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 4 {
            doc.detected_account_last_four = Some(digits[digits.len() - 4..].to_string());
        }
    }

    // Extract ending ledger balance
    let bal_source = LEDGERBAL_RE
        .captures(content)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .unwrap_or(content);

    if let Some(bal_str) = extract_tag(bal_source, &TAG_BALAMT_RE)
        && let Some(bal_cents) = parse_money_cents(&bal_str)
    {
        // Note: credit card OFX files often report balances as negative; keep exact value
        doc.ending_balance_cents = Some(bal_cents);
    }
    if let Some(dt_asof) = extract_tag(bal_source, &TAG_DTASOF_RE) {
        doc.statement_date = parse_date_flexible(&dt_asof, None);
    }

    // Extract <STMTTRN> blocks
    let mut seen_counts: HashMap<(String, i64, String), usize> = HashMap::new();

    for cap in STMTTRN_RE.captures_iter(content) {
        let block = &cap[1];
        let Some(raw_date) = extract_tag(block, &TAG_DTPOSTED_RE) else {
            continue;
        };
        let Some(tx_date) = parse_date_flexible(&raw_date, None) else {
            continue;
        };
        let Some(raw_amt) = extract_tag(block, &TAG_TRNAMT_RE) else {
            continue;
        };
        let Some(amount_cents) = parse_money_cents(&raw_amt) else {
            continue;
        };

        let name = extract_tag(block, &TAG_NAME_RE).unwrap_or_default();
        let memo = extract_tag(block, &TAG_MEMO_RE).unwrap_or_default();
        let raw_description = match (name.is_empty(), memo.is_empty()) {
            (false, false) if !name.eq_ignore_ascii_case(&memo) => format!("{name} — {memo}"),
            (false, _) => name.clone(),
            (true, false) => memo.clone(),
            (true, true) => "OFX Transaction".to_string(),
        };

        let fitid = extract_tag(block, &TAG_FITID_RE);
        let key = (tx_date.clone(), amount_cents, raw_description.to_lowercase());
        let occ = *seen_counts.entry(key).and_modify(|c| *c += 1).or_insert(0);
        let dedup_hash = compute_tx_dedup_hash(&tx_date, amount_cents, &raw_description, occ);

        let merchant_src = if !name.is_empty() {
            &name
        } else {
            &raw_description
        };

        doc.transactions.push(StagedTransaction {
            tx_date,
            post_date: None,
            merchant: normalize_merchant_name(merchant_src),
            raw_description,
            amount_cents,
            category_id: None,
            category_name: None,
            is_transfer: false,
            external_tx_id: fitid,
            dedup_hash,
            is_duplicate: false,
            include: true,
            notes: String::new(),
        });
    }

    if doc.statement_date.is_none() {
        doc.statement_date = doc.transactions.iter().map(|t| t.tx_date.clone()).max();
    }

    if doc.transactions.is_empty() && doc.ending_balance_cents.is_none() {
        doc.warnings
            .push("No transactions or ledger balances found in OFX/QFX file.".to_string());
    }

    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ofx_sgml() {
        let sample = r#"
OFXHEADER:100
<OFX>
<SIGNONMSGSRSV1><SONRS><FI><ORG>Vanguard Bank</ORG></FI></SONRS></SIGNONMSGSRSV1>
<BANKMSGSRSV1><STMTTRNRS><STMTRS>
<BANKACCTFROM><ACCTID>999988881234</ACCTID><ACCTTYPE>CHECKING</ACCTTYPE></BANKACCTFROM>
<BANKTRANLIST>
<STMTTRN>
<TRNTYPE>DEBIT
<DTPOSTED>20261108120000[-5:EST]
<TRNAMT>-62.40
<FITID>202611080001
<NAME>WHOLE FOODS MARKET
<MEMO>GROCERY PURCHASE
</STMTTRN>
</BANKTRANLIST>
<LEDGERBAL><BALAMT>5420.15<DTASOF>20261130</LEDGERBAL>
</STMTRS></STMTTRNRS></BANKMSGSRSV1>
</OFX>
"#;
        let doc = parse_ofx(sample);
        assert_eq!(doc.detected_institution.as_deref(), Some("Vanguard Bank"));
        assert_eq!(doc.detected_account_last_four.as_deref(), Some("1234"));
        assert_eq!(doc.ending_balance_cents, Some(542_015));
        assert_eq!(doc.statement_date.as_deref(), Some("2026-11-30"));
        assert_eq!(doc.transactions.len(), 1);
        assert_eq!(doc.transactions[0].amount_cents, -6_240);
        assert_eq!(
            doc.transactions[0].external_tx_id.as_deref(),
            Some("202611080001")
        );
    }
}
