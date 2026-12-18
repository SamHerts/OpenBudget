use chrono::{Datelike, Local, NaiveDate};

/// Today's calendar date in the server's local time zone.
///
/// Use this (not `Utc::now()`) for anything that means "today", "this month" or "this
/// year": a UTC date flips early in the evening for US users. In Docker the local zone
/// comes from the `TZ` environment variable. Instant timestamps (session expiry, audit
/// times) should stay UTC.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// [`today`] as `YYYY-MM-DD`.
pub fn today_str() -> String {
    today().format("%Y-%m-%d").to_string()
}

/// The current local month as `YYYY-MM`.
pub fn current_ym() -> String {
    today().format("%Y-%m").to_string()
}

/// The current local calendar year.
pub fn current_year() -> i32 {
    today().year()
}

/// Returns the last calendar day of `(year, month)` as a `NaiveDate`.
pub fn last_day_of_month_date(year: i32, month: u32) -> NaiveDate {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(year, month, 28).unwrap())
}

/// Validates reasonable calendar bounds and formats the last day of `(year, month)` as `YYYY-MM-DD`.
pub fn last_day_of_month_str(year: i32, month: u32) -> Option<String> {
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    Some(last_day_of_month_date(year, month).format("%Y-%m-%d").to_string())
}

/// Shifts a `(year, month)` pair (1-indexed month) by `delta` months.
pub fn shift_ym(year: i32, month: i32, delta: i32) -> (i32, i32) {
    let total = year * 12 + (month - 1) + delta;
    (total.div_euclid(12), total.rem_euclid(12) + 1)
}

/// Parses a `YYYY-MM` (or `YYYY-M`) string within reasonable calendar bounds
/// (1900..=2200, 1..=12). The year must be 4 digits and the month 1–2 digits; callers
/// normalize with [`format_ym`]. This is the only month parser; analytics wraps it to
/// return an `AppError`.
pub fn parse_ym(month: &str) -> Option<(i32, u32)> {
    let (y, m) = month.trim().split_once('-')?;
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if y.len() != 4 || !(1..=2).contains(&m.len()) || !all_digits(y) || !all_digits(m) {
        return None;
    }
    let y: i32 = y.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    if !(1..=12).contains(&m) || !(1900..=2200).contains(&y) {
        return None;
    }
    Some((y, m))
}

/// Validates a `YYYY-MM-DD` calendar date and returns it normalized, or `None`.
pub fn normalize_iso_date(raw: &str) -> Option<String> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .ok()
        .map(|d| d.format("%Y-%m-%d").to_string())
}

/// The `YYYY-MM` prefix of a stored `YYYY-MM-DD` date. Returns `None` (rather than
/// panicking on a char boundary) for malformed values.
pub fn ym_prefix(date: &str) -> Option<&str> {
    date.get(..7).filter(|p| parse_ym(p).is_some())
}

/// Formats `(year, month)` as `YYYY-MM`.
pub fn format_ym(year: i32, month: u32) -> String {
    format!("{year:04}-{month:02}")
}

/// Shifts a `YYYY-MM` string by `delta` months (falling back to the input on malformed strings).
pub fn shift_month_str(month: &str, delta: i32) -> String {
    let parts: Vec<&str> = month.split('-').collect();
    if parts.len() != 2 {
        return month.to_string();
    }
    let (Ok(y), Ok(m)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) else {
        return month.to_string();
    };
    let (ny, nm) = shift_ym(y, m, delta);
    format!("{ny:04}-{nm:02}")
}

#[cfg(test)]
mod tests {
    use super::{normalize_iso_date, parse_ym, ym_prefix};

    #[test]
    fn date_helpers_reject_malformed_values_without_panicking() {
        assert_eq!(normalize_iso_date(" 2026-02-28 ").as_deref(), Some("2026-02-28"));
        assert_eq!(normalize_iso_date("2026-02-30"), None);
        assert_eq!(normalize_iso_date("123456é"), None);
        assert_eq!(ym_prefix("2026-11-05"), Some("2026-11"));
        // Byte 7 falls inside the multibyte char: must not panic.
        assert_eq!(ym_prefix("123456é"), None);
        assert_eq!(ym_prefix("abc"), None);
    }

    #[test]
    fn parse_ym_accepts_padded_and_unpadded_months_only() {
        assert_eq!(parse_ym("2025-01"), Some((2025, 1)));
        assert_eq!(parse_ym(" 2025-1 "), Some((2025, 1)));
        assert_eq!(parse_ym("2025-12"), Some((2025, 12)));
        for bad in ["2025-13", "2025-00", "2025-001", "25-01", "02025-01", "2025-+1", "2025", "2025-01-05", "1899-01", ""] {
            assert_eq!(parse_ym(bad), None, "{bad:?}");
        }
    }
}
