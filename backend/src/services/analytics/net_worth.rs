use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate};
use sqlx::SqlitePool;

use crate::date_util::last_day_of_month_date;
use crate::db::models::{Account, BalanceSnapshot};
use crate::error::AppResult;
use crate::services::analytics::timeframes::{
    first_day_of_month, last_day_of_month_str, parse_ym, shift_month, ym_string,
};
use crate::services::analytics::{default_current_month, NetWorthPoint, NetWorthSummary};

pub(super) struct NetWorthContext {
    accounts: Vec<Account>,
    snaps_by_acct: HashMap<String, Vec<BalanceSnapshot>>,
    pub(super) all_snapshot_months: Vec<String>,
    pub(super) today_month: String,
}

impl NetWorthContext {
    pub(super) async fn load(pool: &SqlitePool) -> AppResult<Self> {
        let accounts = sqlx::query_as::<_, Account>(
            "SELECT * FROM accounts WHERE is_archived = 0 AND include_in_net_worth = 1",
        )
        .fetch_all(pool)
        .await?;

        let snapshots = sqlx::query_as::<_, BalanceSnapshot>(
            "SELECT * FROM balance_snapshots ORDER BY snapshot_date ASC",
        )
        .fetch_all(pool)
        .await?;

        let mut snaps_by_acct: HashMap<String, Vec<BalanceSnapshot>> = HashMap::new();
        let mut month_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for s in snapshots {
            if let Some(ym) = crate::date_util::ym_prefix(&s.snapshot_date) {
                month_set.insert(ym.to_string());
            }
            snaps_by_acct.entry(s.account_id.clone()).or_default().push(s);
        }

        Ok(Self {
            accounts,
            snaps_by_acct,
            all_snapshot_months: month_set.into_iter().collect(),
            today_month: default_current_month(),
        })
    }

    pub(super) fn point_at_date(&self, month_label: &str, as_of_date: &str, fallback_current: bool) -> (NetWorthPoint, bool) {
        let mut cash = 0i64;
        let mut investments = 0i64;
        let mut retirement = 0i64;
        let mut other_assets = 0i64;
        let mut liabilities = 0i64;
        let mut has_any_snapshot = false;

        for acct in &self.accounts {
            let bal = self.snaps_by_acct.get(&acct.id).and_then(|list| {
                list.iter()
                    .rev()
                    .find(|s| s.snapshot_date.as_str() <= as_of_date)
                    .map(|s| s.balance_cents)
            });

            if bal.is_some() {
                has_any_snapshot = true;
            }

            let bal = match bal {
                Some(b) => b,
                None if fallback_current => acct.current_balance_cents,
                None => continue,
            };

            if acct.account_class == "liability" {
                liabilities += bal.abs();
            } else {
                match acct.account_type.as_str() {
                    "checking" | "savings" => cash += bal,
                    "investment" => investments += bal,
                    "retirement" | "hsa" => retirement += bal,
                    _ => other_assets += bal,
                }
            }
        }

        let total_assets = cash + investments + retirement + other_assets;
        (
            NetWorthPoint {
                month: month_label.to_string(),
                cash_cents: cash,
                investments_cents: investments,
                retirement_cents: retirement,
                other_assets_cents: other_assets,
                total_assets_cents: total_assets,
                liabilities_cents: liabilities,
                net_worth_cents: total_assets - liabilities,
            },
            has_any_snapshot,
        )
    }

    pub(super) fn point_at_month(&self, month: &str, fallback_current: bool) -> (NetWorthPoint, bool) {
        let month_end = last_day_of_month_str(month);
        self.point_at_date(month, &month_end, fallback_current)
    }

    pub(super) fn period_change(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        is_all_time: bool,
    ) -> (NetWorthPoint, Option<i64>, Option<f64>) {
        let end_month = ym_string(end_date.year(), end_date.month());
        let use_current_for_end = is_all_time || end_month >= self.today_month;

        let (end_point, has_end_snap) = if is_all_time {
            self.point_at_month(&self.today_month, true)
        } else {
            let end_str = end_date.format("%Y-%m-%d").to_string();
            let (pt, has_snap) = self.point_at_date(&end_month, &end_str, use_current_for_end);
            if !has_snap && !use_current_for_end {
                // No historical snapshots exist at all up to end_date; show current net worth without fabricating delta
                let (cur, _) = self.point_at_month(&self.today_month, true);
                return (cur, None, None);
            }
            (pt, has_snap)
        };

        let effective_end_month = if is_all_time {
            self.all_snapshot_months
                .last()
                .cloned()
                .unwrap_or_else(|| self.today_month.clone())
        } else {
            end_month.clone()
        };

        // Determine baseline date for computing period change
        let baseline_opt: Option<NetWorthPoint> = if is_all_time {
            // Earliest snapshot month strictly before the latest snapshot month / today
            self.all_snapshot_months
                .first()
                .filter(|first_m| first_m.as_str() < effective_end_month.as_str())
                .map(|first_m| self.point_at_month(first_m, false).0)
        } else {
            let baseline_date = (start_date - Duration::days(1))
                .format("%Y-%m-%d")
                .to_string();
            let (base_pt, has_base_snap) = self.point_at_date("", &baseline_date, false);
            if has_base_snap {
                Some(base_pt)
            } else {
                // Fallback: earliest snapshot month inside the range strictly before end_month
                let start_ym = ym_string(start_date.year(), start_date.month());
                self.all_snapshot_months
                    .iter()
                    .find(|m| m.as_str() >= start_ym.as_str() && m.as_str() < end_month.as_str())
                    .map(|first_m| self.point_at_month(first_m, false).0)
            }
        };

        if !has_end_snap && !use_current_for_end {
            return (end_point, None, None);
        }

        if let Some(base) = baseline_opt {
            let delta = end_point.net_worth_cents - base.net_worth_cents;
            let pct = if base.net_worth_cents != 0 {
                Some((delta as f64 / base.net_worth_cents.abs() as f64) * 100.0)
            } else {
                None
            };
            (end_point, Some(delta), pct)
        } else {
            (end_point, None, None)
        }
    }

    pub(super) fn summary_for_period(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        is_all_time: bool,
    ) -> NetWorthSummary {
        let (end_pt, period_change_cents, period_change_pct) =
            self.period_change(start_date, end_date, is_all_time);

        // Always compute MoM change for legacy compatibility
        let prev_month = shift_month(&self.today_month, -1);
        let (cur_pt, _) = self.point_at_month(&self.today_month, true);
        let (prev_pt, has_prev) = self.point_at_month(&prev_month, false);
        let monthly_change_cents = if has_prev {
            cur_pt.net_worth_cents - prev_pt.net_worth_cents
        } else {
            0
        };

        NetWorthSummary {
            net_worth_cents: end_pt.net_worth_cents,
            total_assets_cents: end_pt.total_assets_cents,
            total_liabilities_cents: end_pt.liabilities_cents,
            cash_cents: end_pt.cash_cents,
            investments_cents: end_pt.investments_cents,
            retirement_cents: end_pt.retirement_cents,
            other_assets_cents: end_pt.other_assets_cents,
            monthly_change_cents,
            period_change_cents,
            period_change_pct,
        }
    }
}

pub async fn compute_net_worth_history(pool: &SqlitePool, months: i32) -> AppResult<Vec<NetWorthPoint>> {
    let ctx = NetWorthContext::load(pool).await?;
    let effective_months = if months <= 0 {
        // "All" history: span from earliest snapshot month to today_month (clamped to 2..=120)
        if let Some(first_m) = ctx.all_snapshot_months.first() {
            if let (Ok((fy, fm)), Ok((ty, tm))) = (parse_ym(first_m), parse_ym(&ctx.today_month)) {
                let diff = (ty - fy) * 12 + (tm as i32 - fm as i32) + 1;
                diff.clamp(2, 120)
            } else {
                12
            }
        } else {
            12
        }
    } else {
        months.clamp(2, 120)
    };
    let mut points = Vec::new();
    for offset in -(effective_months - 1)..=0 {
        let month = shift_month(&ctx.today_month, offset);
        let (pt, _) = ctx.point_at_month(&month, offset == 0);
        points.push(pt);
    }
    Ok(points)
}

pub async fn compute_current_net_worth(pool: &SqlitePool) -> AppResult<NetWorthSummary> {
    let ctx = NetWorthContext::load(pool).await?;
    let (y, m) = parse_ym(&ctx.today_month)?;
    Ok(ctx.summary_for_period(first_day_of_month(y, m), last_day_of_month_date(y, m), false))
}

