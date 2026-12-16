use chrono::NaiveDate;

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
