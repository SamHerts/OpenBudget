use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::parsers::pdf::{
    detect_account_last_four, extract_money_tokens, extract_period_dates, first_date_after_label,
    first_money_after_label, fmt_cents, ActivityRows,
};
use crate::parsers::{
    parse_date_flexible, parse_money_cents, ParsedDocument, StagedHolding,
    StagedInvestmentStatement,
};

static M1_HERO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(\$[\d,]+\.\d{2})\s*/\s*[\-+]\$").unwrap());

static M1_HOLDING_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*([A-Z]{1,6}(?:\.[A-Z])?)\s+(\d[\d,]*\.\d+|\d+)\s+(\$?[\d,]+\.\d{2})\s+(\$?[\d,]+\.\d{2})\s+(\$?[\d,]+\.\d{2})\s+(\$?\(?[\-+]?\$?[\d,]+\.\d{2}\)?)\s*$",
    )
    .unwrap()
});

static M1_INSTRUMENT_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*([A-Z]{1,6}(?:\.[A-Z])?)\s+(?:Class\s+[A-Z0-9]+|-|[A-Za-z0-9/]+)\s{2,}(.+?)\s{2,}([A-Z0-9]{2,6})\s*$",
    )
    .unwrap()
});

/// M1 activity row: record date, activity date, then the remaining columns.
static M1_ACTIVITY_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(\d{2}/\d{2}/\d{4})\s+\d{2}/\d{2}/\d{4}\s+(\S.*?)\s*$").unwrap()
});
static TRAILING_MONEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$?\(?-?\$?[\d,]+\.\d{2}\)?$").unwrap());
static COLUMN_GAP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());

/// Apex activity row: transaction code, MM/DD/YY date, account type (C/O/M...), rest.
static APEX_ACTIVITY_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([A-Z0-9][A-Z0-9 ]*?)\s+(\d{2}/\d{2}/\d{2})\s+[A-Z]\s+(\S.*?)\s*$").unwrap()
});
static APEX_SEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"SEN\((\d+)\)").unwrap());

static APEX_ACCT_NUM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)ACCOUNT\s+NUMBER\s+([A-Z0-9\-]+)").unwrap());

static APEX_MARGIN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*[TNUOCARI]\s{2,}").unwrap());

static APEX_HOLDING_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(.+?)\s{2,}([A-Z]{1,6}(?:\.[A-Z])?)\s+([CO])\s+(\d[\d,]*(?:\.\d+)?)\s+\$?([\d,]+\.\d{2})\s+\$?([\d,]+\.\d{2})(.*)$",
    )
    .unwrap()
});

static APEX_YIELD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Estimated\s+Yield\s*=\s*(\d+(?:\.\d+)?)%").unwrap());

static APEX_CONTRIB_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bCONTRIBUTION\s+(20\d{2})\s+\$?([\d,]+\.\d{2})").unwrap()
});

static APEX_FMV_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)FAIR\s+MARKET\s+VALUE[^\d\r\n]*\d{1,2}/\d{1,2}/\d{2,4}\s+\$?([\d,]+\.\d{2})")
        .unwrap()
});

static SCHWAB_HOLDING_ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*([A-Za-z][^\r\n]{2,}?)\s{2,}(\d[\d,]*\.\d+)\s+\$?([\d,]+\.\d{2})\s+\$?([\d,]+\.\d{2})\s*$",
    )
    .unwrap()
});

/// Deterministically classify a holding into a normalized asset class.
pub fn classify_holding_asset_class(
    symbol: &str,
    name: &str,
    section_hint: Option<&str>,
) -> &'static str {
    if let Some(sec) = section_hint {
        let sl = sec.to_lowercase();
        if sl.contains("capital preservation")
            || sl.contains("stable value")
            || sl.contains("money market")
            || sl.contains("cash")
        {
            return "cash";
        }
        if sl.contains("bond") || sl.contains("fixed income") || sl.contains("debt") {
            return "fixed_income";
        }
        if sl.contains("international")
            || sl.contains("global")
            || sl.contains("emerging")
            || sl.contains("ex-u.s.")
        {
            return "intl_equity";
        }
        if sl.contains("real estate") || sl.contains("reit") {
            return "real_estate";
        }
        if sl.contains("commodit") || sl.contains("gold") {
            return "commodities";
        }
        if sl.contains("large company")
            || sl.contains("small / mid")
            || sl.contains("small/mid")
            || sl.contains("u.s. stock")
        {
            return "us_equity";
        }
    }

    let sym = symbol.trim().to_uppercase();
    match sym.as_str() {
        "VOO" | "VTI" | "SPY" | "IVV" | "SPLG" | "QQQ" | "QQQM" | "VUG" | "VTV" | "VO" | "VOE"
        | "VOT" | "VB" | "VBR" | "VBK" | "VIG" | "SCHD" | "VYM" | "DGRO" | "HDV" | "JEPI"
        | "JEPQ" | "DES" | "DON" | "DLN" | "FXAIX" | "FSKAX" | "SWPPX" | "SWTSX" | "VFIAX"
        | "VTSAX" | "MAIN" | "BXSL" | "EPD" | "ET" | "ENB" | "BEP" | "BIP" | "DIA" | "IWM"
        | "RSP" | "SCHB" | "SCHX" | "SCHG" | "SCHV" | "ITOT" | "NOBL" | "SPYD" | "SDY" => {
            return "us_equity";
        }
        "VXUS" | "VEA" | "VWO" | "VT" | "IXUS" | "IEFA" | "IEMG" | "IDV" | "DEM" | "VYMI"
        | "SCHF" | "SCHE" | "SCHY" | "FSPSX" | "FTIHX" | "VTIAX" | "ACWI" | "EFA" | "EEM"
        | "VEU" | "VSS" | "SPDW" | "SPEM" => {
            return "intl_equity";
        }
        "BND" | "BNDX" | "AGG" | "BIV" | "BLV" | "BSV" | "VCIT" | "VCSH" | "VCLT" | "VGIT"
        | "VGLT" | "VGSH" | "TIP" | "TLT" | "IEF" | "SHY" | "LQD" | "HYG" | "JNK" | "MUB"
        | "PFFA" | "PFF" | "SCHZ" | "FXNAX" | "VBTLX" | "VTEB" | "FBND" | "GOVT" => {
            return "fixed_income";
        }
        "VNQ" | "VNQI" | "SCHH" | "IYR" | "XLRE" | "O" | "SPG" | "MAA" | "AMT" | "PLD" | "PSA"
        | "VICI" | "DLR" | "EQIX" | "AVB" | "EQR" | "WELL" | "STAG" => {
            return "real_estate";
        }
        "DBC" | "GLD" | "IAU" | "SLV" | "PDBC" | "GSG" | "USO" | "SGOL" | "BAR" | "GLDM" => {
            return "commodities";
        }
        "SGOV" | "BIL" | "SHV" | "USFR" | "TFLO" | "VMFXX" | "SPAXX" | "SWVXX" | "FDLXX"
        | "CASH" | "MMF" | "USD" => {
            return "cash";
        }
        _ => {}
    }

    let nl = name.to_lowercase();
    if nl.contains("real estate")
        || nl.contains("reit")
        || nl.contains("realty income")
        || nl.contains("simon ppty")
        || nl.contains("mid-amer apt")
    {
        return "real_estate";
    }
    if nl.contains("gold") || nl.contains("silver") || nl.contains("commodit") {
        return "commodities";
    }
    if nl.contains("stable value")
        || nl.contains("money market")
        || nl.contains("capital preservation")
        || nl.contains("treasury bill")
    {
        return "cash";
    }
    if nl.contains("bond")
        || nl.contains("fixed income")
        || nl.contains("debt index")
        || nl.contains("treasury")
        || nl.contains("total int bd")
        || nl.contains("preferred")
        || nl.contains("infrcap")
    {
        return "fixed_income";
    }
    if nl.contains("international")
        || nl.contains("intl")
        || nl.contains("emerging")
        || nl.contains("emer mkt")
        || nl.contains("ftse dev")
        || nl.contains("developed")
        || nl.contains("ex-u.s.")
        || nl.contains("ex-us")
        || nl.contains("acwi")
        || nl.contains("total world")
        || nl.contains("global")
        || nl.contains("foreign")
    {
        return "intl_equity";
    }

    "us_equity"
}

fn money_tokens_after_substring(line: &str, needle_lower: &str) -> Option<Vec<i64>> {
    let lower = line.to_lowercase();
    let idx = lower.find(needle_lower)?;
    let tail = &line[idx + needle_lower.len()..];
    let nums = extract_money_tokens(tail);
    if nums.is_empty() {
        None
    } else {
        Some(nums)
    }
}

fn parse_qty(raw: &str) -> Option<f64> {
    raw.trim().replace(',', "").parse::<f64>().ok()
}

fn clean_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn generate_fund_symbol(name: &str) -> String {
    let upper = name.to_uppercase();
    if upper.contains("ORNL") {
        if upper.contains("RUSSELL 2500") {
            return "ORNL-R2500".to_string();
        }
        if upper.contains("MSCI ACWI") || upper.contains("ACWI") {
            return "ORNL-ACWI".to_string();
        }
        if upper.contains("DEBT") || upper.contains("BOND") {
            return "ORNL-DEBT".to_string();
        }
        if upper.contains("EQUITY INDEX") {
            return "ORNL-EQ".to_string();
        }
    }
    if upper.contains("STABLE VALUE") {
        return "STABLE-VAL".to_string();
    }
    // Check if an explicit ticker appears in parentheses, e.g. "(VFIAX)"
    if let Some(open) = upper.rfind('(')
        && let Some(close) = upper[open + 1..].find(')')
    {
        let inner = upper[open + 1..open + 1 + close].trim();
        if (1..=6).contains(&inner.len()) && inner.chars().all(|c| c.is_ascii_uppercase()) {
            return inner.to_string();
        }
    }
    // Deterministic compact initials code
    let words: Vec<&str> = upper
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(*w, "THE" | "OF" | "AND" | "IN" | "A" | "FOR"))
        .take(4)
        .collect();
    let code: String = words
        .iter()
        .map(|w| &w[..w.len().min(3)])
        .collect::<Vec<_>>()
        .join("-");
    if code.is_empty() {
        "FUND".to_string()
    } else {
        code.chars().take(12).collect()
    }
}

/// Deterministic parser for M1 Finance Modern Individual Brokerage statements.
/// Extracts account breakdown, dividends, margin interest, transfers, full holdings table
/// (with cost basis & unrealized P/L), and security descriptions.
pub(super) fn parse_m1_brokerage_statement(text: &str) -> ParsedDocument {
    let (period_start, statement_date) = extract_period_dates(text);
    let last_four = detect_account_last_four(text);

    let mut beginning_balance: i64 = 0;
    let mut ending_balance: Option<i64> = None;
    let mut cash_balance: i64 = 0;
    let mut securities_value: i64 = 0;

    let mut dividends_period: i64 = 0;
    let mut dividends_ytd: i64 = 0;
    let mut fees_period: i64 = 0;
    let mut net_transfers: i64 = 0;
    let mut deposits_period: i64 = 0;

    // 1. Parse Page 1 Account breakdown & Activity summary (first 90 lines, slicing right of labels)
    let page1_end = text.find('\u{0c}').unwrap_or(text.len());
    let page1 = &text[..page1_end];
    for line in page1.lines() {
        let lower = line.to_lowercase();
        if let Some(nums) = money_tokens_after_substring(line, "total portfolio") {
            if nums.len() >= 2 {
                beginning_balance = nums[0];
                ending_balance = Some(nums[1]);
            }
        } else if lower.contains("equities") && !lower.contains("top holdings") {
            if let Some(nums) = money_tokens_after_substring(line, "equities")
                && nums.len() >= 2
            {
                securities_value = nums[1];
            }
        } else if lower.contains("cash") && !lower.contains("cash movement") {
            if let Some(nums) = money_tokens_after_substring(line, "cash")
                && nums.len() >= 2
            {
                cash_balance = nums[1];
            }
        } else if let Some(nums) = money_tokens_after_substring(line, "paid dividends") {
            dividends_period += nums[0];
            if nums.len() >= 2 {
                dividends_ytd += nums[1];
            }
        } else if let Some(nums) = money_tokens_after_substring(line, "substitute payments") {
            dividends_period += nums[0];
            if nums.len() >= 2 {
                dividends_ytd += nums[1];
            }
        } else if let Some(nums) =
            money_tokens_after_substring(line, "fully paid lending proceeds")
        {
            dividends_period += nums[0];
            if nums.len() >= 2 {
                dividends_ytd += nums[1];
            }
        } else if let Some(nums) = money_tokens_after_substring(line, "margin interest") {
            fees_period += nums[0].abs();
        } else if let Some(nums) = money_tokens_after_substring(line, "transfer out") {
            net_transfers -= nums[0].abs();
        } else if let Some(nums) = money_tokens_after_substring(line, "transfer in") {
            net_transfers += nums[0].abs();
            deposits_period += nums[0].abs();
        } else if let Some(nums) = money_tokens_after_substring(line, "cash deposits") {
            net_transfers += nums[0].abs();
            deposits_period += nums[0].abs();
        } else if let Some(nums) = money_tokens_after_substring(line, "deposits")
            && !lower.contains("direct")
        {
            net_transfers += nums[0].abs();
            deposits_period += nums[0].abs();
        }
    }

    // Fallback hero balance: "$7,246.52 / -$2,217.80 [21.00%]"
    if ending_balance.is_none()
        && let Some(cap) = M1_HERO_RE.captures(text)
    {
        ending_balance = parse_money_cents(&cap[1]);
    }

    let (activity, mut warnings) = parse_m1_activity(text, page1);

    // 2. Parse Financial instrument information map (Symbol -> Full Description)
    let mut instrument_names: HashMap<String, String> = HashMap::new();
    let mut in_instruments = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower == "financial instrument information" {
            in_instruments = true;
            continue;
        }
        if lower.starts_with("terms and conditions") {
            in_instruments = false;
            continue;
        }
        if !in_instruments || trimmed.is_empty() || lower.starts_with("symbol ") {
            continue;
        }
        if let Some(cap) = M1_INSTRUMENT_ROW_RE.captures(line) {
            let sym = cap[1].trim().to_uppercase();
            let desc = clean_whitespace(&cap[2]);
            instrument_names.insert(sym, desc);
        }
    }

    // 3. Parse Total portfolio holdings table (can span multiple pages)
    let mut holdings: Vec<StagedHolding> = Vec::new();
    let mut in_total_portfolio = false;
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.contains("symbol")
            && lower.contains("cost basis")
            && lower.contains("market value")
        {
            in_total_portfolio = true;
            continue;
        }
        if lower == "positions held"
            || lower == "positions loaned"
            || lower == "financial instrument information"
            || lower.starts_with("terms and conditions")
            || (in_total_portfolio && lower.starts_with("total "))
        {
            in_total_portfolio = false;
            continue;
        }
        if !in_total_portfolio || trimmed.is_empty() {
            continue;
        }
        if let Some(cap) = M1_HOLDING_ROW_RE.captures(line) {
            let symbol = cap[1].trim().to_uppercase();
            let Some(quantity) = parse_qty(&cap[2]) else {
                continue;
            };
            let Some(price_cents) = parse_money_cents(&cap[3]) else {
                continue;
            };
            let Some(market_value_cents) = parse_money_cents(&cap[4]) else {
                continue;
            };
            let cost_basis_cents = parse_money_cents(&cap[5]);
            let unrealized_gain_cents = parse_money_cents(&cap[6]);
            let name = instrument_names
                .get(&symbol)
                .cloned()
                .unwrap_or_else(|| symbol.clone());
            let asset_class = classify_holding_asset_class(&symbol, &name, None).to_string();

            holdings.push(StagedHolding {
                symbol,
                name,
                asset_class,
                quantity,
                price_cents,
                market_value_cents,
                cost_basis_cents,
                unrealized_gain_cents,
                prior_market_value_cents: None,
                est_annual_income_cents: None,
                yield_bps: None,
                weight_bps: None,
            });
        }
    }

    let holdings_sum: i64 = holdings.iter().map(|h| h.market_value_cents).sum();
    if securities_value == 0 && holdings_sum > 0 {
        securities_value = holdings_sum;
    }
    let ending = ending_balance.unwrap_or(securities_value + cash_balance);

    // Compute per-holding weight within securities/portfolio
    let weight_denom = if securities_value > 0 {
        securities_value
    } else {
        ending.max(1)
    };
    for h in &mut holdings {
        h.weight_bps = Some(((h.market_value_cents as f64 / weight_denom as f64) * 10_000.0).round() as i64);
    }

    let gain_loss_cents = if beginning_balance != 0 {
        ending - beginning_balance - net_transfers
    } else {
        0
    };

    let acct_name = if text.to_lowercase().contains("roth ira") {
        ("M1 Roth IRA", "retirement")
    } else if text.to_lowercase().contains("traditional ira") {
        ("M1 Traditional IRA", "retirement")
    } else {
        ("M1 Individual Brokerage", "investment")
    };

    let inv_stmt = statement_date.as_ref().map(|sd| StagedInvestmentStatement {
        statement_date: sd.clone(),
        period_start,
        beginning_balance_cents: beginning_balance,
        ending_balance_cents: ending,
        cash_balance_cents: cash_balance,
        securities_value_cents: securities_value,
        employee_contributions_cents: deposits_period,
        employer_contributions_cents: 0,
        ytd_employee_contributions_cents: 0,
        ytd_employer_contributions_cents: 0,
        dividends_cents: dividends_period,
        ytd_dividends_cents: dividends_ytd,
        fees_cents: fees_period,
        net_transfers_cents: net_transfers,
        gain_loss_cents,
        ytd_gain_loss_cents: 0,
        vested_balance_cents: None,
        prior_year_end_value_cents: None,
        estimated_annual_income_cents: 0,
        holdings,
    });

    ParsedDocument {
        document_kind: "balance_statement".to_string(),
        parser_used: "M1 Finance Brokerage Statement Parser".to_string(),
        detected_institution: Some("M1 Finance".to_string()),
        detected_account_last_four: last_four,
        suggested_account_name: Some(acct_name.0.to_string()),
        suggested_account_type: Some(acct_name.1.to_string()),
        statement_date,
        ending_balance_cents: ending_balance,
        transactions: activity,
        paystub: None,
        bill: None,
        mortgage: None,
        w2: None,
        tax_return: None,
        investment_statement: inv_stmt,
        csv_headers: None,
        csv_sample_rows: None,
        warnings: std::mem::take(&mut warnings),
    }
}

/// Reads an M1 brokerage statement's Activity table.
///
/// Returns the money moving into or out of the account ("Cash movement" rows: ACH
/// deposits, transfers to the M1 cash account, withdrawals) as transfer transactions.
/// Dividends, trades, interest and fees stay inside the account and are summarized on
/// the investment statement instead. Every row's Net still counts toward the add-up
/// check: the rows must sum to the change in the account's cash balance.
fn parse_m1_activity(text: &str, page1: &str) -> (Vec<crate::parsers::StagedTransaction>, Vec<String>) {
    let mut rows = ActivityRows::default();
    let mut warnings = Vec::new();
    let mut net_total: i64 = 0;
    let mut row_count = 0usize;
    let mut unreadable = 0usize;

    for line in text.lines() {
        let Some(cap) = M1_ACTIVITY_ROW_RE.captures(line) else {
            continue;
        };
        let cols: Vec<&str> = COLUMN_GAP_RE.split(&cap[2]).collect();
        let last = cols.last().copied().unwrap_or_default();
        let Some(net) = TRAILING_MONEY_RE
            .is_match(last)
            .then(|| parse_money_cents(last))
            .flatten()
        else {
            unreadable += 1;
            continue;
        };
        row_count += 1;
        net_total += net;

        if !cols[0].eq_ignore_ascii_case("cash movement") || net == 0 {
            continue;
        }
        let Some(date) = parse_date_flexible(&cap[1], None) else {
            continue;
        };
        let desc = cols.get(1).copied().unwrap_or("Cash movement").trim();
        rows.push(
            date,
            format!("M1 {desc}"),
            format!("Cash movement: {desc}"),
            net,
            true,
            None,
        );
    }

    let on_line = |label: &str| {
        page1
            .lines()
            .find_map(|l| money_tokens_after_substring(l, label))
            .and_then(|v| v.first().copied())
    };
    let (opening, closing) = (on_line("opening balance"), on_line("closing balance"));
    match (opening, closing) {
        (Some(o), Some(c)) if row_count > 0 || o != c => {
            if o + net_total != c {
                warnings.push(format!(
                    "Activity does not add up: cash opened at {}, the {} activity rows net {}, but cash closed at {}. Some rows may be missing.",
                    fmt_cents(o),
                    row_count,
                    fmt_cents(net_total),
                    fmt_cents(c)
                ));
            }
        }
        (Some(_), Some(_)) => {}
        _ => warnings.push(
            "Could not find the cash opening and closing balances; activity was not checked."
                .to_string(),
        ),
    }
    if unreadable > 0 {
        warnings.push(format!("{unreadable} activity row(s) had no readable Net amount."));
    }
    (rows.rows, warnings)
}

/// Remove the single vertical rotated margin letter ("IRA ACCOUNT") that Apex PDFs place at column 0.
fn strip_apex_margin(line: &str) -> String {
    if let Some(m) = APEX_MARGIN_RE.find(line) {
        format!("    {}", &line[m.end()..])
    } else {
        line.to_string()
    }
}

/// Deterministic parser for Apex Clearing / M1 Finance IRA statements (Roth IRA & Traditional IRA).
pub(super) fn parse_apex_m1_ira_statement(text: &str) -> ParsedDocument {
    let (period_start, statement_date) = extract_period_dates(text);

    // Account number like "ACCOUNT NUMBER  5ZZ-12345-10 RR NMA" -> last 4 digits ("4510")
    let last_four = APEX_ACCT_NUM_RE.captures(text).and_then(|c| {
        let digits: String = c[1].chars().filter(|ch| ch.is_ascii_digit()).collect();
        if digits.len() >= 4 {
            Some(digits[digits.len() - 4..].to_string())
        } else {
            None
        }
    });

    let upper_head = text
        .lines()
        .take(50)
        .collect::<Vec<_>>()
        .join("\n")
        .to_uppercase();
    let (acct_name, acct_type) = if upper_head.contains("ROTH IRA") {
        ("M1 Roth IRA", "retirement")
    } else if upper_head.contains("TRADITIONAL IRA") {
        ("M1 Traditional IRA", "retirement")
    } else {
        ("M1 Apex Brokerage", "investment")
    };

    // 1. Page 1 summary (Opening/Closing cash, securities, total equity holdings, dividends)
    let page1_end = text.find('\u{0c}').unwrap_or(text.len());
    let page1 = &text[..page1_end];
    let mut beginning_balance: i64 = 0;
    let mut ending_balance: Option<i64> = None;
    let mut cash_balance: i64 = 0;
    let mut securities_value: i64 = 0;
    let mut dividends_period: i64 = 0;
    let mut dividends_ytd: i64 = 0;

    for line in page1.lines() {
        let ll = line.to_lowercase();
        if ll.contains("total equity holdings")
            || (ll.contains("total priced portfolio") && ending_balance.is_none())
        {
            let nums = extract_money_tokens(line);
            if nums.len() >= 2 {
                beginning_balance = nums[0];
                ending_balance = Some(nums[1]);
            }
        } else if ll.contains("cash account") {
            let nums = extract_money_tokens(line);
            if nums.len() >= 2 {
                cash_balance = nums[1];
            }
        } else if ll.trim().starts_with("securities") {
            let nums = extract_money_tokens(line);
            if nums.len() >= 2 {
                securities_value = nums[1];
            }
        } else if ll.trim().starts_with("dividends")
            || ll.trim().starts_with("substitute payments")
        {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                dividends_period += nums[0];
            }
            if nums.len() >= 2 {
                dividends_ytd += nums[1];
            }
        }
    }

    // 2. Parse Portfolio Summary holdings across pages until "Total Equities"
    let mut raw_holdings: Vec<StagedHolding> = Vec::new();
    let mut in_portfolio = false;
    let mut in_funds_section = false;
    let mut employee_contributions_period: i64 = 0;
    let mut net_transfers_period: i64 = 0;

    for raw_line in text.lines() {
        let line = strip_apex_margin(raw_line);
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        let compact_alpha: String = lower.chars().filter(|c| c.is_ascii_alphabetic()).collect();

        if compact_alpha.starts_with("equitiesoptions") {
            in_portfolio = true;
            continue;
        }
        if lower.starts_with("total equities") || lower.starts_with("total priced portfolio") {
            in_portfolio = false;
            continue;
        }
        if compact_alpha.starts_with("fundspaidandreceived") {
            in_funds_section = true;
            continue;
        }
        if compact_alpha.starts_with("totalfundspaidandreceived")
            || compact_alpha.starts_with("securitiesreceivedanddelivered")
        {
            in_funds_section = false;
            continue;
        }

        if in_funds_section {
            // Capture real external ACH deposits/contributions (ignore internal FFS lending sweeps)
            if !lower.contains("ffs")
                && (lower.contains("ach")
                    || lower.contains("contrib")
                    || lower.contains("deposit")
                    || lower.contains("wire")
                    || lower.contains("withdrawal"))
            {
                let nums = extract_money_tokens(trimmed);
                if let Some(&amt) = nums.last() {
                    if lower.contains("withdrawal") || lower.contains("distribution") {
                        net_transfers_period -= amt.abs();
                    } else {
                        employee_contributions_period += amt.abs();
                        net_transfers_period += amt.abs();
                    }
                }
            }
            continue;
        }

        if !in_portfolio || trimmed.is_empty() {
            continue;
        }

        // Skip repeated page headers
        if lower.starts_with("account number")
            || lower.starts_with("page ")
            || lower.starts_with("portfolio summary")
            || lower.starts_with("description ")
            || lower.starts_with("symbol/")
            || lower.starts_with("cusip")
            || lower.contains("apex c/f")
        {
            continue;
        }

        if let Some(cap) = APEX_YIELD_RE.captures(trimmed) {
            if let Some(last) = raw_holdings.last_mut()
                && let Ok(pct) = cap[1].parse::<f64>()
            {
                last.yield_bps = Some((pct * 100.0).round() as i64);
            }
            continue;
        }

        if let Some(cap) = APEX_HOLDING_ROW_RE.captures(&line) {
            let desc = clean_whitespace(&cap[1]);
            let symbol = cap[2].trim().to_uppercase();
            let Some(quantity) = parse_qty(&cap[4]) else {
                continue;
            };
            let Some(price_cents) = parse_money_cents(&cap[5]) else {
                continue;
            };
            let Some(market_value_cents) = parse_money_cents(&cap[6]) else {
                continue;
            };

            // Parse tail: [optional LAST PERIOD'S MARKET VALUE] [% CHANGE] [optional EST. ANNUAL INCOME] [% OF TOTAL PORTFOLIO]
            let tail_tokens: Vec<&str> = cap[7].split_whitespace().collect();
            let mut prior_market_value_cents: Option<i64> = None;
            let mut est_annual_income_cents: Option<i64> = None;
            let mut weight_bps: Option<i64> = None;

            if !tail_tokens.is_empty() {
                // Last token is always % of total portfolio (e.g. ".397%", "13.913", "73.681")
                let last_tok = tail_tokens[tail_tokens.len() - 1].trim_end_matches('%');
                if let Ok(w_pct) = last_tok.parse::<f64>() {
                    weight_bps = Some((w_pct * 100.0).round() as i64);
                }

                let middle = &tail_tokens[..tail_tokens.len().saturating_sub(1)];
                let mut idx = 0usize;
                // First middle token is prior market value if it contains a decimal point (e.g. "$271.85", "2,379.17")
                if let Some(&first_m) = middle.first()
                    && first_m.contains('.')
                    && !first_m.ends_with('%')
                    && let Some(pmv) = parse_money_cents(first_m)
                {
                    prior_market_value_cents = Some(pmv);
                    idx = 1;
                }
                // Next token is % change (e.g. "-13%", "<-1", "-4", "N/A", "62") -> skip 1 token
                if idx < middle.len() {
                    idx += 1;
                }
                // Next token (if remaining) is Est. Annual Income in whole dollars (e.g. "148", "$1,413")
                if idx < middle.len() {
                    let inc_raw = middle[idx].trim_start_matches('$').replace(',', "");
                    if let Ok(dollars) = inc_raw.parse::<i64>() {
                        est_annual_income_cents = Some(dollars * 100);
                    }
                }
            }

            raw_holdings.push(StagedHolding {
                symbol,
                name: desc,
                asset_class: "us_equity".to_string(),
                quantity,
                price_cents,
                market_value_cents,
                cost_basis_cents: None,
                unrealized_gain_cents: None,
                prior_market_value_cents,
                est_annual_income_cents,
                yield_bps: None,
                weight_bps,
            });
            continue;
        }

        // Continuation line for the previous holding's multi-line description
        if let Some(last) = raw_holdings.last_mut()
            && !trimmed.starts_with("20")
            && trimmed.len() <= 55
            && trimmed.chars().any(|c| c.is_ascii_alphabetic())
            && !lower.contains("statement")
            && !lower.contains("november")
            && !lower.contains("october")
            && !lower.contains("december")
            && !lower.contains("january")
            && !lower.contains("february")
            && !lower.contains("march")
            && !lower.contains("april")
            && !lower.contains("june")
            && !lower.contains("july")
            && !lower.contains("august")
            && !lower.contains("september")
        {
            let extra = clean_whitespace(trimmed);
            if !extra.is_empty() && !last.name.contains(&extra) {
                last.name = format!("{} {}", last.name, extra);
            }
        }
    }

    // Merge split positions (e.g., Type C cash shares + Type O loaned shares for same symbol)
    let mut merged: Vec<StagedHolding> = Vec::new();
    let mut idx_by_sym: HashMap<String, usize> = HashMap::new();
    for mut h in raw_holdings {
        h.asset_class = classify_holding_asset_class(&h.symbol, &h.name, None).to_string();
        if let Some(&pos) = idx_by_sym.get(&h.symbol) {
            let ex = &mut merged[pos];
            ex.quantity += h.quantity;
            ex.market_value_cents += h.market_value_cents;
            if let Some(pmv) = h.prior_market_value_cents {
                ex.prior_market_value_cents = Some(ex.prior_market_value_cents.unwrap_or(0) + pmv);
            }
            if let Some(inc) = h.est_annual_income_cents {
                ex.est_annual_income_cents = Some(ex.est_annual_income_cents.unwrap_or(0) + inc);
            }
            if let Some(w) = h.weight_bps {
                ex.weight_bps = Some(ex.weight_bps.unwrap_or(0) + w);
            }
            if ex.yield_bps.is_none() {
                ex.yield_bps = h.yield_bps;
            }
            // Recompute yield from merged income & value if both exist
            if let Some(inc) = ex.est_annual_income_cents
                && ex.market_value_cents > 0
            {
                ex.yield_bps = Some(((inc as f64 / ex.market_value_cents as f64) * 10_000.0).round() as i64);
            }
        } else {
            idx_by_sym.insert(h.symbol.clone(), merged.len());
            merged.push(h);
        }
    }

    // 3. Parse IRS Current/Prior Year Information section (YTD IRA contributions + prior 12/31 FMV)
    let stmt_year = statement_date
        .as_deref()
        .and_then(|d| d.get(0..4))
        .unwrap_or("");
    let mut ytd_employee_contributions: i64 = 0;
    let mut prior_year_end_value: Option<i64> = None;

    for cap in APEX_CONTRIB_RE.captures_iter(text) {
        if &cap[1] == stmt_year
            && let Some(val) = parse_money_cents(&cap[2])
        {
            ytd_employee_contributions = val;
        }
    }
    if let Some(cap) = APEX_FMV_RE.captures(text) {
        prior_year_end_value = parse_money_cents(&cap[1]);
    }

    let est_annual_income_cents: i64 = merged
        .iter()
        .filter_map(|h| h.est_annual_income_cents)
        .sum();
    let holdings_sum: i64 = merged.iter().map(|h| h.market_value_cents).sum();
    if securities_value == 0 && holdings_sum > 0 {
        securities_value = holdings_sum;
    }
    let ending = ending_balance.unwrap_or(securities_value + cash_balance);

    let gain_loss_cents = if beginning_balance != 0 {
        ending - beginning_balance - net_transfers_period
    } else {
        0
    };
    let ytd_gain_loss_cents = if let Some(py_fmv) = prior_year_end_value {
        ending - py_fmv - ytd_employee_contributions
    } else {
        0
    };

    let inst = if upper_head.contains("M1 FINANCE") {
        "M1 Finance"
    } else {
        "Apex Clearing"
    };

    let inv_stmt = statement_date.as_ref().map(|sd| StagedInvestmentStatement {
        statement_date: sd.clone(),
        period_start,
        beginning_balance_cents: beginning_balance,
        ending_balance_cents: ending,
        cash_balance_cents: cash_balance,
        securities_value_cents: securities_value,
        employee_contributions_cents: employee_contributions_period,
        employer_contributions_cents: 0,
        ytd_employee_contributions_cents: ytd_employee_contributions,
        ytd_employer_contributions_cents: 0,
        dividends_cents: dividends_period,
        ytd_dividends_cents: dividends_ytd,
        fees_cents: 0,
        net_transfers_cents: net_transfers_period,
        gain_loss_cents,
        ytd_gain_loss_cents,
        vested_balance_cents: None,
        prior_year_end_value_cents: prior_year_end_value,
        estimated_annual_income_cents: est_annual_income_cents,
        holdings: merged,
    });

    let (funds, funds_warnings) = parse_apex_funds(text);

    ParsedDocument {
        document_kind: "balance_statement".to_string(),
        parser_used: "Apex Clearing / M1 IRA Statement Parser".to_string(),
        detected_institution: Some(inst.to_string()),
        detected_account_last_four: last_four,
        suggested_account_name: Some(acct_name.to_string()),
        suggested_account_type: Some(acct_type.to_string()),
        statement_date,
        ending_balance_cents: ending_balance,
        transactions: funds,
        paystub: None,
        bill: None,
        mortgage: None,
        w2: None,
        tax_return: None,
        investment_statement: inv_stmt,
        csv_headers: None,
        csv_sample_rows: None,
        warnings: funds_warnings,
    }
}

/// Deterministic parser for Charles Schwab Workplace 401(k) / Retirement Plan statements.
/// Extracts period & YTD contributions, employer match, fees, market gain/loss, vested balance,
/// and per-fund asset allocation & holdings.
/// Reads the "Funds Paid and Received" section of an Apex statement.
///
/// ACH deposits and withdrawals, wires and distributions become transfer transactions,
/// keyed by Apex's SEN reference. "CONTRIBUTION 2026" lines are IRS memo entries for the
/// same deposits and are skipped; "XFER ... FFS" lines are internal cash sweeps. The rows
/// must add up to the section's "Total Funds Paid And Received" debit and credit totals.
fn parse_apex_funds(text: &str) -> (Vec<crate::parsers::StagedTransaction>, Vec<String>) {
    let mut rows = ActivityRows::default();
    let mut warnings = Vec::new();
    let lines: Vec<String> = text.lines().map(strip_apex_margin).collect();
    let (mut debits, mut credits) = (0i64, 0i64);
    let mut memo_count = 0usize;
    let mut unknown: Vec<String> = Vec::new();
    let mut totals: Option<Vec<i64>> = None;
    let mut in_section = false;

    for (idx, line) in lines.iter().enumerate() {
        let squashed: String = line.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
        if squashed.contains("TOTALFUNDSPAIDANDRECEIVED") {
            totals = Some(extract_money_tokens(line));
            in_section = false;
            continue;
        }
        if squashed.contains("FUNDSPAIDANDRECEIVED") {
            in_section = true;
            continue;
        }
        if squashed.starts_with("SECURITIESRECEIVEDANDDELIVERED") || squashed.starts_with("TOTAL") {
            in_section = false;
            continue;
        }
        if !in_section {
            continue;
        }
        let Some(cap) = APEX_ACTIVITY_ROW_RE.captures(line) else {
            continue;
        };
        let cols: Vec<&str> = COLUMN_GAP_RE.split(&cap[3]).collect();
        let desc = cols[0].trim().to_uppercase();
        if desc.contains("CONTRIBUTION") {
            memo_count += 1;
            continue;
        }
        // Year-end IRS valuation memo; not a cash amount.
        if desc.starts_with("FAIR MARKET VALUE") {
            continue;
        }
        let last = cols.last().copied().unwrap_or_default();
        let Some(amount) = (cols.len() > 1 && last.contains('.'))
            .then(|| parse_money_cents(last))
            .flatten()
            .map(i64::abs)
        else {
            unknown.push(desc);
            continue;
        };
        // Income paid in cash stays in the account.
        if matches!(cap[1].trim(), "DIVIDEND" | "INTEREST" | "SUB PAY") {
            credits += amount;
            continue;
        }
        if desc.starts_with("XFER CASH FROM") {
            debits += amount;
            continue;
        }
        if desc.starts_with("XFER") && desc.ends_with("TO CASH") {
            credits += amount;
            continue;
        }
        let inflow = desc.contains("DEPOSIT") || desc.contains("WIRE IN") || desc.contains("RECEIVED");
        let outflow = desc.contains("WITHDRAW")
            || desc.contains("DISBURSE")
            || desc.contains("DISTRIBUTION")
            || desc.contains("WIRE OUT");
        if inflow == outflow {
            unknown.push(desc);
            continue;
        }
        let Some(date) = parse_date_flexible(&cap[2], None) else {
            continue;
        };
        let sen = lines
            .iter()
            .skip(idx + 1)
            .take(2)
            .find_map(|l| APEX_SEN_RE.captures(l).map(|c| c[1].to_string()));
        let signed = if inflow {
            credits += amount;
            amount
        } else {
            debits += amount;
            -amount
        };
        let label = clean_whitespace(cols[0]);
        rows.push(
            date,
            format!("IRA {}", title_case(&label)),
            label,
            signed,
            true,
            sen.map(|s| format!("apex-sen:{s}")),
        );
    }

    let deposits = rows.rows.iter().filter(|t| t.amount_cents > 0).count();
    if memo_count > 0 && memo_count != deposits {
        warnings.push(format!(
            "Found {memo_count} contribution memo line(s) but {deposits} deposit(s); some deposits may be missing."
        ));
    }
    let (want_debits, want_credits) = match totals.as_deref() {
        Some([d, c, ..]) => (Some(*d), Some(*c)),
        // A lone total is the only non-empty column.
        Some([t]) if debits == 0 => (Some(0), Some(*t)),
        Some([t]) if credits == 0 => (Some(*t), Some(0)),
        _ => (None, None),
    };
    if let (Some(wd), Some(wc)) = (want_debits, want_credits)
        && (wd != debits || wc != credits)
    {
        warnings.push(format!(
            "Funds Paid and Received does not add up: rows total {} debits and {} credits, but the statement totals are {} and {}.",
            fmt_cents(debits),
            fmt_cents(credits),
            fmt_cents(wd),
            fmt_cents(wc)
        ));
    }
    if !unknown.is_empty() {
        warnings.push(format!(
            "Unrecognized Funds Paid and Received line(s), not imported: {}",
            unknown.join(", ")
        ));
    }
    (rows.rows, warnings)
}

fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            if w.len() <= 3 && w.chars().all(|c| c.is_ascii_uppercase()) {
                return w.to_string();
            }
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn parse_schwab_401k_statement(text: &str) -> ParsedDocument {
    let (period_start, period_end) = extract_period_dates(text);
    let statement_date = period_end
        .or_else(|| first_date_after_label(text, &["value as of", "as of"], None));

    let mut ending_balance = first_money_after_label(
        text,
        &[
            "your account value",
            "ending value",
            "total account value",
            "your account balance is",
        ],
    );

    let mut beginning_balance: i64 = 0;
    let mut prior_year_end_value: Option<i64> = None;
    let mut employee_contrib_period: i64 = 0;
    let mut employee_contrib_ytd: i64 = 0;
    let mut employer_contrib_period: i64 = 0;
    let mut employer_contrib_ytd: i64 = 0;
    let mut fees_period: i64 = 0;
    let mut gain_loss_period: i64 = 0;
    let mut gain_loss_ytd: i64 = 0;
    let mut vested_balance: Option<i64> = None;

    // 1. Parse "Change in Plan Account Value" (2 columns: This Period, This Year)
    for line in text.lines() {
        let lower = line.to_lowercase();
        let trimmed = lower.trim();
        if trimmed.starts_with("beginning value") {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                beginning_balance = nums[0];
            }
            if nums.len() >= 2 {
                prior_year_end_value = Some(nums[1]);
            }
        } else if trimmed.starts_with("your contributions") {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                employee_contrib_period = nums[0];
            }
            if nums.len() >= 2 {
                employee_contrib_ytd = nums[1];
            }
        } else if trimmed.starts_with("employer contributions") {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                employer_contrib_period = nums[0];
            }
            if nums.len() >= 2 {
                employer_contrib_ytd = nums[1];
            }
        } else if trimmed.starts_with("individual transaction fees")
            || trimmed.starts_with("plan administration and other")
        {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                fees_period += nums[0].abs();
            }
        } else if trimmed.starts_with("gain/loss/net income") {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                gain_loss_period = nums[0];
            }
            if nums.len() >= 2 {
                gain_loss_ytd = nums[1];
            }
        } else if trimmed.starts_with("ending value") {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                ending_balance = Some(nums[0]);
            }
        } else if trimmed.starts_with("vested amount") {
            let nums = extract_money_tokens(line);
            if !nums.is_empty() {
                vested_balance = Some(nums[0]);
            }
        }
    }

    // 2. Parse "Asset Allocation and Account Value" holdings table on Page 2
    let mut holdings: Vec<StagedHolding> = Vec::new();
    let mut in_alloc_table = false;
    let mut current_section: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.contains("asset allocation and account value") {
            in_alloc_table = true;
            continue;
        }
        if in_alloc_table && lower.starts_with("total account value") {
            in_alloc_table = false;
            continue;
        }
        if !in_alloc_table || trimmed.is_empty() {
            continue;
        }

        // Track category / subcategory headings (e.g., "STOCKS & STOCK FUNDS 95%", "Large Company 75%")
        if lower.starts_with("stocks & stock funds")
            || lower.starts_with("large company")
            || lower.starts_with("small / mid company")
            || lower.starts_with("small/mid company")
            || lower.starts_with("international / global")
            || lower.starts_with("international/global")
            || lower.starts_with("bonds & bond funds")
            || lower.starts_with("capital preservation funds")
            || lower.starts_with("target date")
            || lower.starts_with("balanced")
        {
            current_section = Some(trimmed.to_string());
            continue;
        }

        if let Some(cap) = SCHWAB_HOLDING_ROW_RE.captures(line) {
            let name = clean_whitespace(&cap[1]);
            let Some(quantity) = parse_qty(&cap[2]) else {
                continue;
            };
            let Some(price_cents) = parse_money_cents(&cap[3]) else {
                continue;
            };
            let Some(market_value_cents) = parse_money_cents(&cap[4]) else {
                continue;
            };
            let symbol = generate_fund_symbol(&name);
            let asset_class =
                classify_holding_asset_class(&symbol, &name, current_section.as_deref())
                    .to_string();

            holdings.push(StagedHolding {
                symbol,
                name,
                asset_class,
                quantity,
                price_cents,
                market_value_cents,
                cost_basis_cents: None,
                unrealized_gain_cents: None,
                prior_market_value_cents: None,
                est_annual_income_cents: None,
                yield_bps: None,
                weight_bps: None,
            });
        }
    }

    let holdings_sum: i64 = holdings.iter().map(|h| h.market_value_cents).sum();
    let ending = ending_balance.unwrap_or(holdings_sum);
    let weight_denom = ending.max(1);
    for h in &mut holdings {
        h.weight_bps =
            Some(((h.market_value_cents as f64 / weight_denom as f64) * 10_000.0).round() as i64);
    }

    let cash_balance: i64 = holdings
        .iter()
        .filter(|h| h.asset_class == "cash")
        .map(|h| h.market_value_cents)
        .sum();
    let securities_value = ending - cash_balance;

    let plan_name = if text.to_uppercase().contains("ORNL") {
        "Schwab 401(k) — ORNL"
    } else {
        "Schwab 401(k)"
    };

    let inv_stmt = statement_date.as_ref().map(|sd| StagedInvestmentStatement {
        statement_date: sd.clone(),
        period_start,
        beginning_balance_cents: beginning_balance,
        ending_balance_cents: ending,
        cash_balance_cents: cash_balance,
        securities_value_cents: securities_value,
        employee_contributions_cents: employee_contrib_period,
        employer_contributions_cents: employer_contrib_period,
        ytd_employee_contributions_cents: employee_contrib_ytd,
        ytd_employer_contributions_cents: employer_contrib_ytd,
        dividends_cents: 0,
        ytd_dividends_cents: 0,
        fees_cents: fees_period,
        net_transfers_cents: employee_contrib_period + employer_contrib_period,
        gain_loss_cents: gain_loss_period,
        ytd_gain_loss_cents: gain_loss_ytd,
        vested_balance_cents: vested_balance,
        prior_year_end_value_cents: prior_year_end_value,
        estimated_annual_income_cents: 0,
        holdings,
    });

    ParsedDocument {
        document_kind: "balance_statement".to_string(),
        parser_used: "Charles Schwab 401(k) Statement Parser".to_string(),
        detected_institution: Some("Charles Schwab".to_string()),
        detected_account_last_four: None,
        suggested_account_name: Some(plan_name.to_string()),
        suggested_account_type: Some("retirement".to_string()),
        statement_date,
        ending_balance_cents: ending_balance,
        transactions: Vec::new(),
        paystub: None,
        bill: None,
        mortgage: None,
        w2: None,
        tax_return: None,
        investment_statement: inv_stmt,
        csv_headers: None,
        csv_sample_rows: None,
        warnings: Vec::new(),
    }
}
