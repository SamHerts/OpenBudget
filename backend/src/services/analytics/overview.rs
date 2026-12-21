use std::collections::HashMap;

use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::services::analytics::bills::compute_bills_for_month;
use crate::services::analytics::cashflow::{
    CASHFLOW_JOIN, INCOME_CENTS, IN_CASH_FLOW_ACCOUNT, IS_SPENDING, SPENDING_CENTS,
};
use crate::services::analytics::net_worth::NetWorthContext;
use crate::services::analytics::saved::{
    monthly_target, retirement_withdrawals, saved_by_month, sum_parts, SavedInvestedSummary,
};
use crate::services::analytics::timeframes::{
    build_timeframe_summaries, enumerate_months, month_span_inclusive, parse_ym, resolve_range,
    ym_string,
};
use crate::services::analytics::{
    CategorySpendItem, MerchantSpendItem, MonthlyDashboardOverview, MonthlyTrendPoint,
    OverviewRequest, OverviewTimeframe,
};

pub async fn compute_dashboard_overview(
    pool: &SqlitePool,
    req: &OverviewRequest,
) -> AppResult<MonthlyDashboardOverview> {
    let (ay, am) = parse_ym(&req.anchor_month)?;
    let normalized_anchor = ym_string(ay, am);
    let normalized_req = OverviewRequest {
        timeframe: req.timeframe,
        anchor_month: normalized_anchor.clone(),
        start_date: req.start_date.clone(),
        end_date: req.end_date.clone(),
    };

    // 1. Load all-time monthly aggregates in a single fast SQL query (powers trends, All-Time bounds, & timeframe comparison table)
    let monthly_sql = format!(
        r#"
        SELECT
            substr(t.tx_date, 1, 7) AS ym,
            COALESCE(SUM({INCOME_CENTS}), 0),
            COALESCE(SUM({SPENDING_CENTS}), 0),
            COUNT(*)
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        GROUP BY ym
        ORDER BY ym ASC
        "#
    );
    let monthly_rows: Vec<(String, i64, i64, i64)> = sqlx::query_as(&monthly_sql)
    .fetch_all(pool)
    .await?;

    let mut monthly_aggs: HashMap<String, (i64, i64, i64)> = HashMap::with_capacity(monthly_rows.len());
    for (ym, inc, spd, cnt) in &monthly_rows {
        monthly_aggs.insert(ym.clone(), (*inc, *spd, *cnt));
    }

    let all_tx_bounds: Option<(String, String)> = sqlx::query_as::<_, (Option<String>, Option<String>)>(&format!(
        r#"
        SELECT MIN(t.tx_date), MAX(t.tx_date)
        FROM transactions t
        WHERE t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        "#
    ))
    .fetch_one(pool)
    .await
    .map(|(min_d, max_d)| min_d.zip(max_d))?;

    let nw_ctx = NetWorthContext::load(pool).await?;
    let all_snap_bounds: Option<(String, String)> = nw_ctx
        .all_snapshot_months
        .first()
        .cloned()
        .zip(nw_ctx.all_snapshot_months.last().cloned());

    let resolved = resolve_range(&normalized_req, all_tx_bounds.clone(), all_snap_bounds.clone())?;
    let start_str = resolved.start_date.format("%Y-%m-%d").to_string();
    let end_str = resolved.end_date.format("%Y-%m-%d").to_string();

    // 2. Period totals & active month count
    let (income_cents, spending_cents, transaction_count, active_month_count): (i64, i64, i64, i64) =
        sqlx::query_as(&format!(
            r#"
            SELECT
                COALESCE(SUM({INCOME_CENTS}), 0),
                COALESCE(SUM({SPENDING_CENTS}), 0),
                COUNT(*),
                COUNT(DISTINCT substr(t.tx_date, 1, 7))
            FROM transactions t
            {CASHFLOW_JOIN}
            WHERE t.tx_date >= ?1
              AND t.tx_date <= ?2
              AND t.is_transfer = 0
              AND t.is_excluded = 0
              AND {IN_CASH_FLOW_ACCOUNT}
            "#
        ))
        .bind(&start_str)
        .bind(&end_str)
        .fetch_one(pool)
        .await?;
    let active_month_count = active_month_count as i32;

    // 3. Previous comparison period totals
    let (prev_income_cents, prev_spending_cents, comparison_label) =
        if let Some((prev_start, prev_end, comp_label)) = &resolved.prev_range {
            let ps = prev_start.format("%Y-%m-%d").to_string();
            let pe = prev_end.format("%Y-%m-%d").to_string();
            let (pi, ps_cents): (i64, i64) = sqlx::query_as(&format!(
                r#"
                SELECT
                    COALESCE(SUM({INCOME_CENTS}), 0),
                    COALESCE(SUM({SPENDING_CENTS}), 0)
                FROM transactions t
                {CASHFLOW_JOIN}
                WHERE t.tx_date >= ?1
                  AND t.tx_date <= ?2
                  AND t.is_transfer = 0
                  AND t.is_excluded = 0
                  AND {IN_CASH_FLOW_ACCOUNT}
                "#
            ))
            .bind(&ps)
            .bind(&pe)
            .fetch_one(pool)
            .await?;
            (pi, ps_cents, Some(comp_label.clone()))
        } else {
            (0, 0, None)
        };

    let net_savings = income_cents - spending_cents;
    let savings_rate_pct = if income_cents > 0 {
        (net_savings as f64 / income_cents as f64) * 100.0
    } else {
        0.0
    };
    let spending_delta_pct = if prev_spending_cents > 0 {
        Some(((spending_cents - prev_spending_cents) as f64 / prev_spending_cents as f64) * 100.0)
    } else {
        None
    };
    let income_delta_pct = if prev_income_cents > 0 {
        Some(((income_cents - prev_income_cents) as f64 / prev_income_cents as f64) * 100.0)
    } else {
        None
    };

    let avg_month_denom: i64 = if resolved.timeframe == OverviewTimeframe::Month {
        1
    } else if active_month_count > 0 {
        active_month_count as i64
    } else {
        resolved.month_count.max(1) as i64
    };
    let avg_monthly_income_cents = income_cents / avg_month_denom;
    let avg_monthly_spending_cents = spending_cents / avg_month_denom;
    let avg_monthly_savings_cents = net_savings / avg_month_denom;

    let budget_multiplier: f64 = match resolved.timeframe {
        OverviewTimeframe::Month => 1.0,
        OverviewTimeframe::Custom if !resolved.is_full_calendar_months => {
            (resolved.day_count as f64 / 30.4375).max(1.0 / 30.4375)
        }
        _ => avg_month_denom as f64,
    };

    // 3b. Saved/Invested over the selected range
    let saved_in_range = saved_by_month(pool, Some(&start_str), Some(&end_str)).await?;
    let saved_parts = sum_parts(saved_in_range.values());
    let saved_total = saved_parts.total();
    let saved_target_monthly = monthly_target(pool).await?;
    let rate_base_cents = income_cents + saved_parts.payroll_cents();
    let saved_invested = SavedInvestedSummary {
        total_cents: saved_total,
        parts: saved_parts,
        rate_pct: if rate_base_cents > 0 {
            (saved_total as f64 / rate_base_cents as f64) * 100.0
        } else {
            0.0
        },
        rate_base_cents,
        avg_monthly_cents: saved_total / avg_month_denom,
        monthly_target_cents: saved_target_monthly,
        target_cents: saved_target_monthly.map(|t| (t as f64 * budget_multiplier).round() as i64),
        retirement_withdrawals: retirement_withdrawals(pool, Some(&start_str), Some(&end_str))
            .await?,
    };

    // 4. Spending by category over selected range
    type CatSpendRow = (Option<String>, String, String, Option<i64>, i64, i64);
    // Refunds net against their category; a category whose refunds exceed its charges
    // in the range is left out of the breakdown (it still reduces total spending).
    let cat_rows: Vec<CatSpendRow> = sqlx::query_as(&format!(
        r#"
        SELECT
            c.id,
            COALESCE(c.name, 'Uncategorized') AS cname,
            COALESCE(c.color, '#71717a') AS ccolor,
            c.monthly_budget_cents,
            COALESCE(SUM({SPENDING_CENTS}), 0) AS spent,
            COUNT(*) AS cnt
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.tx_date >= ?1
          AND t.tx_date <= ?2
          AND {IS_SPENDING}
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        GROUP BY c.id, cname, ccolor, c.monthly_budget_cents
        HAVING spent > 0
        ORDER BY spent DESC
        "#
    ))
    .bind(&start_str)
    .bind(&end_str)
    .fetch_all(pool)
    .await?;

    // A single-month view adds any rollover carried into that month to the budget.
    let rollover_in = if resolved.timeframe == OverviewTimeframe::Month {
        crate::services::budgets::rollover_in_by_category(pool, &start_str[..7]).await?
    } else {
        Default::default()
    };

    let spending_by_category = cat_rows
        .into_iter()
        .map(
            |(category_id, category_name, color, monthly_budget_cents, spent_cents, tx_cnt)| {
                let pct = if spending_cents > 0 {
                    (spent_cents as f64 / spending_cents as f64) * 100.0
                } else {
                    0.0
                };
                let rollover_cents = category_id
                    .as_ref()
                    .and_then(|id| rollover_in.get(id).copied())
                    .filter(|_| monthly_budget_cents.is_some());
                let scaled_budget = monthly_budget_cents.map(|b| {
                    (b as f64 * budget_multiplier).round() as i64 + rollover_cents.unwrap_or(0)
                });
                CategorySpendItem {
                    category_id,
                    category_name,
                    color,
                    spent_cents,
                    budget_cents: scaled_budget,
                    monthly_budget_cents,
                    rollover_cents,
                    avg_monthly_spent_cents: spent_cents / avg_month_denom,
                    percent_of_spending: pct,
                    transaction_count: tx_cnt,
                }
            },
        )
        .collect();

    // 5. Top merchants over selected range
    let merchant_rows: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
        r#"
        SELECT t.merchant, COALESCE(SUM({SPENDING_CENTS}), 0) AS spent, COUNT(*) AS cnt
        FROM transactions t
        {CASHFLOW_JOIN}
        WHERE t.tx_date >= ?1
          AND t.tx_date <= ?2
          AND {IS_SPENDING}
          AND t.is_transfer = 0
          AND t.is_excluded = 0
          AND {IN_CASH_FLOW_ACCOUNT}
        GROUP BY t.merchant
        HAVING spent > 0
        ORDER BY spent DESC
        LIMIT 8
        "#
    ))
    .bind(&start_str)
    .bind(&end_str)
    .fetch_all(pool)
    .await?;

    let top_merchants = merchant_rows
        .into_iter()
        .map(|(merchant, spent_cents, transaction_count)| MerchantSpendItem {
            merchant,
            spent_cents,
            transaction_count,
        })
        .collect();

    // 6. Cashflow & Net Worth monthly trends across trend range
    let trend_span = month_span_inclusive(&resolved.trend_start_month, &resolved.trend_end_month);
    let trend_months: Vec<String> = if trend_span <= 120 {
        enumerate_months(&resolved.trend_start_month, &resolved.trend_end_month)
    } else {
        monthly_rows
            .iter()
            .filter(|(ym, _, _, _)| {
                ym.as_str() >= resolved.trend_start_month.as_str()
                    && ym.as_str() <= resolved.trend_end_month.as_str()
            })
            .map(|(ym, _, _, _)| ym.clone())
            .collect()
    };

    let custom_month_map: Option<HashMap<String, (i64, i64)>> =
        if resolved.timeframe == OverviewTimeframe::Custom && !resolved.is_full_calendar_months {
            let rows: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
                r#"
                SELECT
                    substr(t.tx_date, 1, 7) AS ym,
                    COALESCE(SUM({INCOME_CENTS}), 0),
                    COALESCE(SUM({SPENDING_CENTS}), 0)
                FROM transactions t
                {CASHFLOW_JOIN}
                WHERE t.tx_date >= ?1
                  AND t.tx_date <= ?2
                  AND t.is_transfer = 0
                  AND t.is_excluded = 0
                  AND {IN_CASH_FLOW_ACCOUNT}
                GROUP BY ym
                ORDER BY ym ASC
                "#
            ))
            .bind(&start_str)
            .bind(&end_str)
            .fetch_all(pool)
            .await?;
            Some(rows.into_iter().map(|(m, i, s)| (m, (i, s))).collect())
        } else {
            None
        };

    // Partial-month custom ranges count only the selected days, like income and spending.
    let saved_months = if custom_month_map.is_some() {
        saved_in_range
    } else {
        saved_by_month(pool, None, None).await?
    };

    let mut monthly_trends = Vec::with_capacity(trend_months.len());
    let mut net_worth_trend = Vec::with_capacity(trend_months.len());

    for m in &trend_months {
        let (inc, spd) = if let Some(ref cmap) = custom_month_map {
            cmap.get(m).copied().unwrap_or((0, 0))
        } else {
            monthly_aggs
                .get(m)
                .map(|&(i, s, _)| (i, s))
                .unwrap_or((0, 0))
        };
        let net = inc - spd;
        let rate = if inc > 0 {
            (net as f64 / inc as f64) * 100.0
        } else {
            0.0
        };
        monthly_trends.push(MonthlyTrendPoint {
            month: m.clone(),
            income_cents: inc,
            spending_cents: spd,
            net_cents: net,
            savings_rate_pct: rate,
            saved_invested_cents: saved_months.get(m).map(|p| p.total()).unwrap_or(0),
        });

        let (nw_pt, _) = nw_ctx.point_at_month(m, m.as_str() >= nw_ctx.today_month.as_str());
        net_worth_trend.push(nw_pt);
    }

    let (pending_inbox_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM documents WHERE status = 'staged'")
            .fetch_one(pool)
            .await?;

    let net_worth = nw_ctx.summary_for_period(
        resolved.start_date,
        resolved.end_date,
        resolved.timeframe == OverviewTimeframe::AllTime,
    );

    let timeframe_summaries = build_timeframe_summaries(
        &normalized_anchor,
        &monthly_aggs,
        all_tx_bounds.as_ref(),
        all_snap_bounds.as_ref(),
        &nw_ctx,
    )?;

    let bills = compute_bills_for_month(pool, &resolved.bills_month).await?;

    Ok(MonthlyDashboardOverview {
        month: normalized_anchor,
        timeframe: resolved.timeframe.as_str().to_string(),
        timeframe_label: resolved.label,
        date_range_label: resolved.date_range_label,
        start_date: start_str,
        end_date: end_str,
        month_count: resolved.month_count,
        active_month_count,
        day_count: resolved.day_count,
        transaction_count,
        income_cents,
        spending_cents,
        net_savings_cents: net_savings,
        savings_rate_pct,
        avg_monthly_income_cents,
        avg_monthly_spending_cents,
        avg_monthly_savings_cents,
        prev_month_spending_cents: prev_spending_cents,
        spending_delta_pct,
        prev_income_cents,
        income_delta_pct,
        comparison_label,
        bills_month: resolved.bills_month,
        pending_inbox_count,
        net_worth,
        spending_by_category,
        top_merchants,
        monthly_trends,
        net_worth_trend,
        timeframe_summaries,
        bills,
        saved_invested,
    })
}

pub async fn compute_monthly_overview(
    pool: &SqlitePool,
    month: &str,
) -> AppResult<MonthlyDashboardOverview> {
    compute_dashboard_overview(pool, &OverviewRequest::month(month)).await
}

