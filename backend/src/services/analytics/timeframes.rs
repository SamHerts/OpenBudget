use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, Utc};

pub(super) use crate::date_util::shift_month_str as shift_month;
use crate::date_util::last_day_of_month_date;
use crate::error::{AppError, AppResult};
use crate::services::analytics::net_worth::NetWorthContext;
use crate::services::analytics::{OverviewRequest, OverviewTimeframe, TimeframeSummaryItem};

pub(super) fn parse_ym(month: &str) -> AppResult<(i32, u32)> {
    let parts: Vec<&str> = month.trim().split('-').collect();
    if parts.len() != 2 {
        return Err(AppError::BadRequest(format!(
            "Invalid month '{month}'. Expected YYYY-MM."
        )));
    }
    let y: i32 = parts[0]
        .parse()
        .map_err(|_| AppError::BadRequest(format!("Invalid year in month '{month}'")))?;
    let m: u32 = parts[1]
        .parse()
        .map_err(|_| AppError::BadRequest(format!("Invalid month number in '{month}'")))?;
    if !(1..=12).contains(&m) || !(1900..=2200).contains(&y) {
        return Err(AppError::BadRequest(format!(
            "Out-of-range month '{month}'. Expected YYYY-MM."
        )));
    }
    Ok((y, m))
}

fn parse_iso_date(s: &str, field_name: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest(format!(
            "Invalid {field_name} date '{s}'. Expected YYYY-MM-DD."
        ))
    })
}

pub(super) fn first_day_of_month(y: i32, m: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, 1).expect("valid first day of month")
}

pub(super) fn last_day_of_month_str(month: &str) -> String {
    match parse_ym(month) {
        Ok((y, m)) => last_day_of_month_date(y, m).format("%Y-%m-%d").to_string(),
        Err(_) => format!("{month}-31"),
    }
}

pub(super) fn ym_string(y: i32, m: u32) -> String {
    format!("{y:04}-{m:02}")
}

pub(super) fn month_span_inclusive(start_ym: &str, end_ym: &str) -> i32 {
    let (Ok((sy, sm)), Ok((ey, em))) = (parse_ym(start_ym), parse_ym(end_ym)) else {
        return 1;
    };
    let diff = (ey * 12 + em as i32) - (sy * 12 + sm as i32) + 1;
    diff.max(1)
}

fn month_short_name(m: u32) -> &'static str {
    match m {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "",
    }
}

fn month_full_name(m: u32) -> &'static str {
    match m {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}

fn format_month_range_label(start_ym: &str, end_ym: &str) -> String {
    let (Ok((sy, sm)), Ok((ey, em))) = (parse_ym(start_ym), parse_ym(end_ym)) else {
        return format!("{start_ym} – {end_ym}");
    };
    if sy == ey && sm == em {
        format!("{} {ey}", month_short_name(em))
    } else if sy == ey {
        format!("{} – {} {ey}", month_short_name(sm), month_short_name(em))
    } else {
        format!(
            "{} {sy} – {} {ey}",
            month_short_name(sm),
            month_short_name(em)
        )
    }
}

fn format_date_range_label(start: NaiveDate, end: NaiveDate) -> String {
    let is_full_months = start.day() == 1
        && end == last_day_of_month_date(end.year(), end.month());
    if is_full_months {
        return format_month_range_label(
            &ym_string(start.year(), start.month()),
            &ym_string(end.year(), end.month()),
        );
    }
    if start.year() == end.year() {
        format!(
            "{} {} – {} {}, {}",
            month_short_name(start.month()),
            start.day(),
            month_short_name(end.month()),
            end.day(),
            end.year()
        )
    } else {
        format!(
            "{} {}, {} – {} {}, {}",
            month_short_name(start.month()),
            start.day(),
            start.year(),
            month_short_name(end.month()),
            end.day(),
            end.year()
        )
    }
}


pub(super) struct ResolvedRange {
    pub(super) timeframe: OverviewTimeframe,
    pub(super) label: String,
    pub(super) date_range_label: String,
    pub(super) start_date: NaiveDate,
    pub(super) end_date: NaiveDate,
    pub(super) start_month: String,
    pub(super) end_month: String,
    pub(super) month_count: i32,
    pub(super) day_count: i64,
    pub(super) is_full_calendar_months: bool,
    pub(super) prev_range: Option<(NaiveDate, NaiveDate, String)>,
    pub(super) trend_start_month: String,
    pub(super) trend_end_month: String,
    pub(super) bills_month: String,
}

pub(super) fn enumerate_months(start_ym: &str, end_ym: &str) -> Vec<String> {
    let span = month_span_inclusive(start_ym, end_ym);
    if span <= 1 {
        return vec![end_ym.to_string()];
    }
    let mut out = Vec::with_capacity(span as usize);
    for i in 0..span {
        out.push(shift_month(start_ym, i));
    }
    out
}

pub(super) fn resolve_range(
    req: &OverviewRequest,
    all_tx_bounds: Option<(String, String)>, // (min_tx_date, max_tx_date)
    all_snap_bounds: Option<(String, String)>, // (min_snap_month, max_snap_month)
) -> AppResult<ResolvedRange> {
    let (ay, am) = parse_ym(&req.anchor_month)?;
    let anchor_month = ym_string(ay, am);
    let current_year = Utc::now().year();

    match req.timeframe {
        OverviewTimeframe::Month => {
            let start_date = first_day_of_month(ay, am);
            let end_date = last_day_of_month_date(ay, am);
            let prev_m = shift_month(&anchor_month, -1);
            let (py, pm) = parse_ym(&prev_m)?;
            let prev_start = first_day_of_month(py, pm);
            let prev_end = last_day_of_month_date(py, pm);
            let comp = format!("vs. {}", format_month_range_label(&prev_m, &prev_m));
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::Month,
                label: format!("{} {ay}", month_full_name(am)),
                date_range_label: format_month_range_label(&anchor_month, &anchor_month),
                start_date,
                end_date,
                start_month: anchor_month.clone(),
                end_month: anchor_month.clone(),
                month_count: 1,
                day_count: (end_date - start_date).num_days() + 1,
                is_full_calendar_months: true,
                prev_range: Some((prev_start, prev_end, comp)),
                trend_start_month: shift_month(&anchor_month, -11),
                trend_end_month: anchor_month.clone(),
                bills_month: anchor_month,
            })
        }
        OverviewTimeframe::ThreeMonths => {
            let start_month = shift_month(&anchor_month, -2);
            let (sy, sm) = parse_ym(&start_month)?;
            let start_date = first_day_of_month(sy, sm);
            let end_date = last_day_of_month_date(ay, am);
            let prev_start_m = shift_month(&anchor_month, -5);
            let prev_end_m = shift_month(&anchor_month, -3);
            let (psy, psm) = parse_ym(&prev_start_m)?;
            let (pey, pem) = parse_ym(&prev_end_m)?;
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::ThreeMonths,
                label: "Last 3 Months".to_string(),
                date_range_label: format_month_range_label(&start_month, &anchor_month),
                start_date,
                end_date,
                start_month: start_month.clone(),
                end_month: anchor_month.clone(),
                month_count: 3,
                day_count: (end_date - start_date).num_days() + 1,
                is_full_calendar_months: true,
                prev_range: Some((
                    first_day_of_month(psy, psm),
                    last_day_of_month_date(pey, pem),
                    "vs. prior 3M".to_string(),
                )),
                trend_start_month: start_month,
                trend_end_month: anchor_month.clone(),
                bills_month: anchor_month,
            })
        }
        OverviewTimeframe::SixMonths => {
            let start_month = shift_month(&anchor_month, -5);
            let (sy, sm) = parse_ym(&start_month)?;
            let start_date = first_day_of_month(sy, sm);
            let end_date = last_day_of_month_date(ay, am);
            let prev_start_m = shift_month(&anchor_month, -11);
            let prev_end_m = shift_month(&anchor_month, -6);
            let (psy, psm) = parse_ym(&prev_start_m)?;
            let (pey, pem) = parse_ym(&prev_end_m)?;
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::SixMonths,
                label: "Last 6 Months".to_string(),
                date_range_label: format_month_range_label(&start_month, &anchor_month),
                start_date,
                end_date,
                start_month: start_month.clone(),
                end_month: anchor_month.clone(),
                month_count: 6,
                day_count: (end_date - start_date).num_days() + 1,
                is_full_calendar_months: true,
                prev_range: Some((
                    first_day_of_month(psy, psm),
                    last_day_of_month_date(pey, pem),
                    "vs. prior 6M".to_string(),
                )),
                trend_start_month: start_month,
                trend_end_month: anchor_month.clone(),
                bills_month: anchor_month,
            })
        }
        OverviewTimeframe::Ytd => {
            let start_month = ym_string(ay, 1);
            let start_date = first_day_of_month(ay, 1);
            let end_date = last_day_of_month_date(ay, am);
            let prev_year = ay - 1;
            let prev_start = first_day_of_month(prev_year, 1);
            let prev_end = last_day_of_month_date(prev_year, am);
            let is_past_full_year = ay < current_year && am == 12;
            let label = if is_past_full_year {
                format!("{ay} Full Year")
            } else {
                format!("{ay} Year to Date")
            };
            let comp = if is_past_full_year {
                format!("vs. {prev_year}")
            } else {
                format!("vs. {prev_year} YTD")
            };
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::Ytd,
                label,
                date_range_label: format_month_range_label(&start_month, &anchor_month),
                start_date,
                end_date,
                start_month: start_month.clone(),
                end_month: anchor_month.clone(),
                month_count: am as i32,
                day_count: (end_date - start_date).num_days() + 1,
                is_full_calendar_months: true,
                prev_range: Some((prev_start, prev_end, comp)),
                trend_start_month: start_month,
                trend_end_month: anchor_month.clone(),
                bills_month: anchor_month,
            })
        }
        OverviewTimeframe::TwelveMonths => {
            let start_month = shift_month(&anchor_month, -11);
            let (sy, sm) = parse_ym(&start_month)?;
            let start_date = first_day_of_month(sy, sm);
            let end_date = last_day_of_month_date(ay, am);
            let prev_start_m = shift_month(&anchor_month, -23);
            let prev_end_m = shift_month(&anchor_month, -12);
            let (psy, psm) = parse_ym(&prev_start_m)?;
            let (pey, pem) = parse_ym(&prev_end_m)?;
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::TwelveMonths,
                label: "Last 12 Months".to_string(),
                date_range_label: format_month_range_label(&start_month, &anchor_month),
                start_date,
                end_date,
                start_month: start_month.clone(),
                end_month: anchor_month.clone(),
                month_count: 12,
                day_count: (end_date - start_date).num_days() + 1,
                is_full_calendar_months: true,
                prev_range: Some((
                    first_day_of_month(psy, psm),
                    last_day_of_month_date(pey, pem),
                    "vs. prior 12M".to_string(),
                )),
                trend_start_month: start_month,
                trend_end_month: anchor_month.clone(),
                bills_month: anchor_month,
            })
        }
        OverviewTimeframe::AllTime => {
            let bounds_ym: Option<(String, String)> = all_tx_bounds
                .and_then(|(min_d, max_d)| {
                    if min_d.len() >= 7 && max_d.len() >= 7 {
                        Some((min_d[..7].to_string(), max_d[..7].to_string()))
                    } else {
                        None
                    }
                })
                .or(all_snap_bounds);

            if let Some((start_month, end_month)) = bounds_ym
                && let (Ok((sy, sm)), Ok((ey, em))) =
                    (parse_ym(&start_month), parse_ym(&end_month))
            {
                let start_date = first_day_of_month(sy, sm);
                let end_date = last_day_of_month_date(ey, em);
                let month_count = month_span_inclusive(&start_month, &end_month);
                return Ok(ResolvedRange {
                    timeframe: OverviewTimeframe::AllTime,
                    label: "All Time".to_string(),
                    date_range_label: format_month_range_label(&start_month, &end_month),
                    start_date,
                    end_date,
                    start_month: start_month.clone(),
                    end_month: end_month.clone(),
                    month_count,
                    day_count: (end_date - start_date).num_days() + 1,
                    is_full_calendar_months: true,
                    prev_range: None,
                    trend_start_month: start_month,
                    trend_end_month: end_month,
                    bills_month: anchor_month,
                });
            }

            let start_date = first_day_of_month(ay, am);
            let end_date = last_day_of_month_date(ay, am);
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::AllTime,
                label: "All Time".to_string(),
                date_range_label: "No transactions yet".to_string(),
                start_date,
                end_date,
                start_month: anchor_month.clone(),
                end_month: anchor_month.clone(),
                month_count: 1,
                day_count: (end_date - start_date).num_days() + 1,
                is_full_calendar_months: true,
                prev_range: None,
                trend_start_month: anchor_month.clone(),
                trend_end_month: anchor_month.clone(),
                bills_month: anchor_month,
            })
        }
        OverviewTimeframe::Custom => {
            let start_date = match req.start_date.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(s) => parse_iso_date(s, "start")?,
                None => {
                    let sm = shift_month(&anchor_month, -2);
                    let (sy, sm_num) = parse_ym(&sm)?;
                    first_day_of_month(sy, sm_num)
                }
            };
            let end_date = match req.end_date.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(s) => parse_iso_date(s, "end")?,
                None => last_day_of_month_date(ay, am),
            };
            if start_date > end_date {
                return Err(AppError::BadRequest(
                    "Start date must be on or before end date".to_string(),
                ));
            }
            let start_month = ym_string(start_date.year(), start_date.month());
            let end_month = ym_string(end_date.year(), end_date.month());
            let month_count = month_span_inclusive(&start_month, &end_month);
            let day_count = (end_date - start_date).num_days() + 1;
            let is_full_calendar_months = start_date.day() == 1
                && end_date == last_day_of_month_date(end_date.year(), end_date.month());
            let prev_end = start_date - Duration::days(1);
            let prev_start = prev_end - Duration::days(day_count - 1);
            let comp = if is_full_calendar_months {
                format!("vs. prior {month_count}M")
            } else {
                format!("vs. prior {day_count}d")
            };
            Ok(ResolvedRange {
                timeframe: OverviewTimeframe::Custom,
                label: "Custom Range".to_string(),
                date_range_label: format_date_range_label(start_date, end_date),
                start_date,
                end_date,
                start_month: start_month.clone(),
                end_month: end_month.clone(),
                month_count,
                day_count,
                is_full_calendar_months,
                prev_range: Some((prev_start, prev_end, comp)),
                trend_start_month: start_month,
                trend_end_month: end_month.clone(),
                bills_month: end_month,
            })
        }
    }
}

pub(super) fn build_timeframe_summaries(
    anchor_month: &str,
    monthly_aggs: &HashMap<String, (i64, i64, i64)>,
    all_tx_bounds: Option<&(String, String)>,
    all_snap_bounds: Option<&(String, String)>,
    nw_ctx: &NetWorthContext,
) -> AppResult<Vec<TimeframeSummaryItem>> {
    let presets: &[(OverviewTimeframe, &str)] = &[
        (OverviewTimeframe::Month, "1 Month"),
        (OverviewTimeframe::ThreeMonths, "3 Months"),
        (OverviewTimeframe::SixMonths, "6 Months"),
        (OverviewTimeframe::Ytd, "YTD"),
        (OverviewTimeframe::TwelveMonths, "12 Months"),
        (OverviewTimeframe::AllTime, "All Time"),
    ];

    let mut out = Vec::with_capacity(presets.len());

    for &(tf, base_label) in presets {
        let req = OverviewRequest {
            timeframe: tf,
            anchor_month: anchor_month.to_string(),
            start_date: None,
            end_date: None,
        };
        let resolved = resolve_range(
            &req,
            all_tx_bounds.cloned(),
            all_snap_bounds.cloned(),
        )?;

        let mut income = 0i64;
        let mut spending = 0i64;
        let mut tx_count = 0i64;
        let mut active_months = 0i32;

        for (ym, &(inc, spd, cnt)) in monthly_aggs {
            if ym.as_str() >= resolved.start_month.as_str()
                && ym.as_str() <= resolved.end_month.as_str()
            {
                income += inc;
                spending += spd;
                tx_count += cnt;
                if cnt > 0 {
                    active_months += 1;
                }
            }
        }

        let net = income - spending;
        let savings_rate = if income > 0 {
            (net as f64 / income as f64) * 100.0
        } else {
            0.0
        };
        let denom = if tf == OverviewTimeframe::Month {
            1i64
        } else if active_months > 0 {
            active_months as i64
        } else {
            resolved.month_count.max(1) as i64
        };

        let (_, nw_change, nw_pct) = nw_ctx.period_change(
            resolved.start_date,
            resolved.end_date,
            tf == OverviewTimeframe::AllTime,
        );

        let label = if tf == OverviewTimeframe::Ytd {
            let (ay, am) = parse_ym(anchor_month)?;
            if ay < Utc::now().year() && am == 12 {
                format!("{ay} Year")
            } else {
                format!("{ay} YTD")
            }
        } else {
            base_label.to_string()
        };

        out.push(TimeframeSummaryItem {
            key: tf.as_str().to_string(),
            label,
            date_range_label: resolved.date_range_label,
            start_date: resolved.start_date.format("%Y-%m-%d").to_string(),
            end_date: resolved.end_date.format("%Y-%m-%d").to_string(),
            month_count: resolved.month_count,
            active_month_count: active_months,
            income_cents: income,
            spending_cents: spending,
            net_savings_cents: net,
            savings_rate_pct: savings_rate,
            avg_monthly_income_cents: income / denom,
            avg_monthly_spending_cents: spending / denom,
            avg_monthly_savings_cents: net / denom,
            transaction_count: tx_count,
            net_worth_change_cents: nw_change,
            net_worth_change_pct: nw_pct,
        });
    }

    Ok(out)
}

