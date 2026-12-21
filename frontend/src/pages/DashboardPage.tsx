import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowDownRight,
  ArrowUpRight,
  Check,
  ChevronRight,
  Database,
  ExternalLink,
  Inbox,
  PiggyBank,
  TrendingUp,
  Upload,
} from 'lucide-react';
import { api } from '../lib/api';
import { useAiStatus } from '../lib/aiContext';
import {
  currentMonthKey,
  formatMoney,
  formatMonthLabel,
  formatPct,
  formatShortMonth,
} from '../lib/format';
import type {
  BillStatusItem,
  CategorySpendItem,
  MerchantSpendItem,
  MonthlyAiInsights,
  MonthlyDashboardOverview,
  OverviewQueryParams,
  OverviewTimeframe,
  OverviewViewState,
  PageKey,
  TimeframeSummaryItem,
  TransactionsFilterIntent,
} from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import { CashflowTrendChart, CategoryDonutChart } from '../components/charts/SpendingCharts';
import { NetWorthStackedChart } from '../components/charts/NetWorthCharts';
import { TimeframeToolbar } from '../components/dashboard/TimeframeToolbar';
import { TimeframeBreakdownTable } from '../components/dashboard/TimeframeBreakdownTable';
import { CategoryBudgetsCard } from '../components/dashboard/CategoryBudgetsCard';
import { AiInsightsCard } from '../components/dashboard/AiInsightsCard';
import { SavedInvestedCard } from '../components/dashboard/SavedInvestedCard';

interface DashboardPageProps {
  viewState: OverviewViewState;
  onChangeViewState: (updater: (prev: OverviewViewState) => OverviewViewState) => void;
  onNavigate: (page: PageKey) => void;
  onOpenTransactions: (intent: TransactionsFilterIntent) => void;
  onOpenBills: (month?: string) => void;
  onOpenBudgets: (month?: string) => void;
  onDataChanged: () => void;
}

export function DashboardPage({
  viewState,
  onChangeViewState,
  onNavigate,
  onOpenTransactions,
  onOpenBills,
  onOpenBudgets,
  onDataChanged,
}: DashboardPageProps) {
  const { aiStatus } = useAiStatus();
  const todayMonth = currentMonthKey();
  const currentYear = Number.parseInt(todayMonth.slice(0, 4), 10);

  const { timeframe, month, ytdYear, customStart, customEnd, chartMode } = viewState;

  const [overview, setOverview] = useState<MonthlyDashboardOverview | null>(null);
  const [insights, setInsights] = useState<MonthlyAiInsights | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadingInsights, setLoadingInsights] = useState(false);
  const [loadingDemo, setLoadingDemo] = useState(false);
  const [payingBillId, setPayingBillId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const queryParams = useMemo<OverviewQueryParams>(() => {
    if (timeframe === 'ytd') {
      const anchor = ytdYear === currentYear ? todayMonth : `${ytdYear}-12`;
      return { timeframe: 'ytd', month: anchor };
    }
    if (timeframe === 'all') {
      return { timeframe: 'all', month: todayMonth };
    }
    if (timeframe === 'custom') {
      return {
        timeframe: 'custom',
        month: todayMonth,
        start: customStart,
        end: customEnd,
      };
    }
    return { timeframe, month };
  }, [timeframe, month, ytdYear, currentYear, todayMonth, customStart, customEnd]);

  const load = useCallback(async () => {
    if (timeframe === 'custom' && customStart && customEnd && customStart > customEnd) {
      setError('Start date must be on or before end date.');
      return;
    }
    setLoading(true);
    try {
      const ov = await api.dashboardOverview(queryParams);
      setOverview(ov);
      setInsights(null);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading dashboard');
    } finally {
      setLoading(false);
    }
  }, [queryParams, timeframe, customStart, customEnd]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleLoadDemo = async () => {
    setLoadingDemo(true);
    setError(null);
    try {
      await api.loadDemoData();
      await load();
      onDataChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading demo data');
    } finally {
      setLoadingDemo(false);
    }
  };

  const handleGenerateInsights = async () => {
    setLoadingInsights(true);
    setError(null);
    try {
      const res = await api.monthlyInsights(queryParams);
      setInsights(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'AI insights request failed');
    } finally {
      setLoadingInsights(false);
    }
  };

  const handleMarkBillPaid = async (b: BillStatusItem) => {
    if (!overview) return;
    setPayingBillId(b.bill.id);
    try {
      await api.markBillPaid(b.bill.id, {
        billing_month: overview.bills_month,
        due_date: b.due_date,
        amount_cents: b.actual_amount_cents,
      });
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed marking bill as paid');
    } finally {
      setPayingBillId(null);
    }
  };

  const handleSelectTimeframe = (next: OverviewTimeframe) => {
    onChangeViewState((prev) => {
      if (next === 'ytd') {
        const anchorYear = Number.parseInt(prev.month.slice(0, 4), 10);
        return {
          ...prev,
          timeframe: next,
          ytdYear: Number.isNaN(anchorYear) ? currentYear : Math.min(anchorYear, currentYear),
        };
      }
      return { ...prev, timeframe: next };
    });
  };

  const handleSelectSummaryRow = (rowKey: Exclude<OverviewTimeframe, 'custom'>) => {
    onChangeViewState((prev) => {
      const nextMonth =
        overview && (rowKey === 'month' || rowKey === '3m' || rowKey === '6m' || rowKey === '12m')
          ? overview.month
          : prev.month;
      const anchorYear = Number.parseInt(nextMonth.slice(0, 4), 10);
      return {
        ...prev,
        timeframe: rowKey,
        month: nextMonth,
        ytdYear:
          rowKey === 'ytd'
            ? Number.isNaN(anchorYear)
              ? currentYear
              : Math.min(anchorYear, currentYear)
            : prev.ytdYear,
      };
    });
  };

  const periodDateFilter = useCallback(
    (ov: MonthlyDashboardOverview): Pick<TransactionsFilterIntent, 'month' | 'fromDate' | 'toDate'> =>
      ov.timeframe === 'month'
        ? { month: ov.month }
        : { fromDate: ov.start_date, toDate: ov.end_date },
    []
  );

  const openPeriodTransactions = (
    direction: 'all' | 'expense' | 'income',
    contextTitle: string
  ) => {
    if (!overview) return;
    onOpenTransactions({
      ...periodDateFilter(overview),
      direction,
      includeTransfers: false,
      includeExcluded: false,
      contextTitle,
      contextSubtitle: `${overview.timeframe_label} (${overview.date_range_label})`,
      returnTo: 'dashboard',
      returnLabel: `Back to Overview (${overview.timeframe_label})`,
    });
  };

  const openCategoryTransactions = (cat: CategorySpendItem) => {
    if (!overview) return;
    onOpenTransactions({
      ...periodDateFilter(overview),
      categoryId: cat.category_id ?? '__uncategorized__',
      direction: 'expense',
      includeTransfers: false,
      includeExcluded: false,
      contextTitle: `Category: ${cat.category_name}`,
      contextSubtitle: `${overview.timeframe_label} (${overview.date_range_label})`,
      returnTo: 'dashboard',
      returnLabel: `Back to Overview (${overview.timeframe_label})`,
    });
  };

  const openMerchantTransactions = (m: MerchantSpendItem) => {
    if (!overview) return;
    onOpenTransactions({
      ...periodDateFilter(overview),
      merchant: m.merchant,
      direction: 'expense',
      includeTransfers: false,
      includeExcluded: false,
      contextTitle: `Merchant: ${m.merchant}`,
      contextSubtitle: `${overview.timeframe_label} (${overview.date_range_label})`,
      returnTo: 'dashboard',
      returnLabel: `Back to Overview (${overview.timeframe_label})`,
    });
  };

  const openSummaryTransactions = (row: TimeframeSummaryItem) => {
    onOpenTransactions({
      ...(row.key === 'month'
        ? { month: row.start_date.slice(0, 7) }
        : { fromDate: row.start_date, toDate: row.end_date }),
      direction: 'all',
      includeTransfers: false,
      includeExcluded: false,
      contextTitle: `All Cashflow — ${row.label}`,
      contextSubtitle: row.date_range_label,
      returnTo: 'dashboard',
      returnLabel: 'Back to Overview',
    });
  };

  const handleDrillIntoMonth = (targetMonth: string) => {
    if (timeframe === 'month' && month === targetMonth) {
      onOpenTransactions({
        month: targetMonth,
        direction: 'all',
        includeTransfers: false,
        includeExcluded: false,
        contextTitle: `Cashflow — ${formatMonthLabel(targetMonth)}`,
        contextSubtitle: 'Internal transfers excluded',
        returnTo: 'dashboard',
        returnLabel: `Back to Overview (${formatMonthLabel(targetMonth)})`,
      });
      return;
    }
    onChangeViewState((prev) => ({ ...prev, timeframe: 'month', month: targetMonth }));
  };

  const hasAnyHistory =
    overview?.timeframe_summaries.some((s) => s.transaction_count > 0) ?? false;

  const isEmpty =
    overview &&
    !hasAnyHistory &&
    overview.income_cents === 0 &&
    overview.spending_cents === 0 &&
    overview.net_worth.total_assets_cents === 0 &&
    overview.net_worth.total_liabilities_cents === 0;

  const isSingleMonth = overview ? overview.timeframe === 'month' : timeframe === 'month';
  const isShortCustom =
    overview !== null && overview.timeframe === 'custom' && overview.day_count < 28;
  const isMultiMonth = !isSingleMonth && !isShortCustom;

  const shortTimeframeBadge = useMemo(() => {
    switch (timeframe) {
      case 'month':
        return 'MoM';
      case '3m':
        return '3M';
      case '6m':
        return '6M';
      case 'ytd':
        return ytdYear < currentYear ? `${ytdYear}` : 'YTD';
      case '12m':
        return '12M';
      case 'all':
        return 'All';
      case 'custom':
        return 'Period';
    }
  }, [timeframe, ytdYear, currentYear]);

  const spendingCardLabel = useMemo(() => {
    switch (timeframe) {
      case 'month':
        return 'Monthly Spending';
      case '3m':
        return '3-Month Spending';
      case '6m':
        return '6-Month Spending';
      case 'ytd':
        return ytdYear < currentYear ? `${ytdYear} Spending` : 'YTD Spending';
      case '12m':
        return '12-Month Spending';
      case 'all':
        return 'All-Time Spending';
      case 'custom':
        return 'Period Spending';
    }
  }, [timeframe, ytdYear, currentYear]);

  const incomeCardLabel = useMemo(() => {
    switch (timeframe) {
      case 'month':
        return 'Monthly Income';
      case '3m':
        return '3-Month Income';
      case '6m':
        return '6-Month Income';
      case 'ytd':
        return ytdYear < currentYear ? `${ytdYear} Income` : 'YTD Income';
      case '12m':
        return '12-Month Income';
      case 'all':
        return 'All-Time Income';
      case 'custom':
        return 'Period Income';
    }
  }, [timeframe, ytdYear, currentYear]);

  const cashflowChartTitle = useMemo(() => {
    if (!overview) return 'Income vs. Spending';
    if (overview.timeframe === 'month') return '12-Month Income vs. Spending';
    if (overview.timeframe === 'all') return 'All-Time Monthly Income vs. Spending';
    return `${overview.timeframe_label} — Income vs. Spending`;
  }, [overview]);

  const netWorthChartTitle = useMemo(() => {
    if (!overview) return 'Net Worth Trajectory';
    if (overview.timeframe === 'month') return '12-Month Net Worth Trajectory';
    return `${overview.timeframe_label} — Net Worth Trajectory`;
  }, [overview]);

  const netWorthTrend = useMemo(() => {
    if (!overview) return undefined;
    const change = overview.net_worth.period_change_cents;
    if (change === null) return undefined;
    const pctStr =
      overview.net_worth.period_change_pct !== null
        ? ` (${formatPct(overview.net_worth.period_change_pct, true)})`
        : ` ${shortTimeframeBadge}`;
    return {
      label: `${formatMoney(change, { showSign: true, compact: true })}${timeframe === 'month' ? ' MoM' : pctStr}`,
      tone:
        change > 0
          ? ('positive' as const)
          : change < 0
            ? ('negative' as const)
            : ('neutral' as const),
    };
  }, [overview, shortTimeframeBadge, timeframe]);

  const spendingSubtext = useMemo(() => {
    if (!overview) return '';
    if (isSingleMonth) {
      return `Prev month: ${formatMoney(overview.prev_month_spending_cents)}`;
    }
    if (isShortCustom) {
      const perDay = Math.round(overview.spending_cents / Math.max(1, overview.day_count));
      const base = `Avg ${formatMoney(perDay)}/day (${overview.day_count}d)`;
      if (overview.comparison_label && overview.prev_month_spending_cents > 0) {
        return `${base} • ${overview.comparison_label}: ${formatMoney(overview.prev_month_spending_cents, { compact: true })}`;
      }
      return base;
    }
    const avgPart = `Avg ${formatMoney(overview.avg_monthly_spending_cents)}/mo`;
    if (overview.comparison_label && overview.prev_month_spending_cents > 0) {
      return `${avgPart} • ${overview.comparison_label}: ${formatMoney(overview.prev_month_spending_cents, { compact: true })}`;
    }
    if (overview.active_month_count > 0 && overview.active_month_count < overview.month_count) {
      return `${avgPart} (${overview.active_month_count} of ${overview.month_count} mo with data)`;
    }
    return `${avgPart} • ${overview.transaction_count} txns`;
  }, [overview, isSingleMonth, isShortCustom]);

  const incomeSubtext = useMemo(() => {
    if (!overview) return '';
    if (isSingleMonth) {
      return overview.prev_income_cents > 0
        ? `Prev month: ${formatMoney(overview.prev_income_cents)}`
        : 'Excludes internal transfers & card payments';
    }
    if (isShortCustom) {
      const perDay = Math.round(overview.income_cents / Math.max(1, overview.day_count));
      return `Avg ${formatMoney(perDay)}/day • Excludes transfers`;
    }
    const avgPart = `Avg ${formatMoney(overview.avg_monthly_income_cents)}/mo`;
    if (overview.comparison_label && overview.prev_income_cents > 0) {
      return `${avgPart} • ${overview.comparison_label}: ${formatMoney(overview.prev_income_cents, { compact: true })}`;
    }
    return `${avgPart} • Excludes internal transfers`;
  }, [overview, isSingleMonth, isShortCustom]);

  const savingsSubtext = useMemo(() => {
    if (!overview) return '';
    if (isSingleMonth) {
      return `Savings rate: ${formatPct(overview.savings_rate_pct)}`;
    }
    if (isShortCustom) {
      return `${overview.day_count} days • Savings rate: ${formatPct(overview.savings_rate_pct)}`;
    }
    return `Avg ${formatMoney(overview.avg_monthly_savings_cents, { showSign: true })}/mo • ${overview.active_month_count || overview.month_count} mo`;
  }, [overview, isSingleMonth, isShortCustom]);

  return (
    <div className="space-y-6">
      <TimeframeToolbar
        viewState={viewState}
        overview={overview}
        todayMonth={todayMonth}
        currentYear={currentYear}
        onChangeViewState={onChangeViewState}
        onSelectTimeframe={handleSelectTimeframe}
      />

      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-3 text-sm text-rose-400">
          {error}
        </div>
      )}

      {/* Pending Inbox Banner */}
      {overview && overview.pending_inbox_count > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-indigo-500/30 bg-indigo-500/10 px-5 py-3.5">
          <div className="flex items-center gap-3">
            <Inbox className="h-5 w-5 text-indigo-400" />
            <span className="text-sm font-medium text-indigo-200">
              You have <strong>{overview.pending_inbox_count}</strong> parsed document
              {overview.pending_inbox_count > 1 ? 's' : ''} waiting for review in Documents.
            </span>
          </div>
          <button
            onClick={() => onNavigate('documents')}
            className="rounded-xl bg-indigo-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            Review Now
          </button>
        </div>
      )}

      {/* Empty State Onboarding */}
      {isEmpty && (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-8 text-center dark:border-slate-700 dark:bg-slate-900/60">
          <h2 className="text-lg font-semibold">Welcome to HomeBudget!</h2>
          <p className="mx-auto mt-1 max-w-xl text-sm text-slate-500 dark:text-slate-400">
            Drop your first credit card statement, bank CSV/OFX, utility bill, or paystub—or load a
            realistic 6-month sample dataset to explore the dashboard right away.
          </p>
          <div className="mt-5 flex flex-wrap justify-center gap-3">
            <button
              onClick={() => onNavigate('documents')}
              className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2.5 text-sm font-semibold text-white hover:bg-indigo-500"
            >
              <Upload className="h-4 w-4" />
              Drop Statements
            </button>
            <button
              onClick={handleLoadDemo}
              disabled={loadingDemo}
              className="inline-flex items-center gap-2 rounded-xl border border-slate-300 px-4 py-2.5 text-sm font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
            >
              <Database className="h-4 w-4" />
              {loadingDemo ? 'Seeding demo data...' : 'Load 6-Month Demo Data'}
            </button>
          </div>
        </div>
      )}

      {/* Top KPI Cards & Overview Sections */}
      {overview && (
        <div className={`space-y-6 transition-opacity ${loading ? 'opacity-70' : 'opacity-100'}`}>
          <div data-ai-target="dashboard-kpis" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
            <KpiCard
              label="Personal Net Worth"
              value={formatMoney(overview.net_worth.net_worth_cents)}
              subtext={`Assets ${formatMoney(overview.net_worth.total_assets_cents, { compact: true })} • Debt ${formatMoney(overview.net_worth.total_liabilities_cents, { compact: true })}`}
              trend={netWorthTrend}
              icon={<TrendingUp className="h-4 w-4" />}
              accent="indigo"
              onClick={() => onNavigate('networth')}
              actionHint="Open Net Worth & Accounts"
            />
            <KpiCard
              label={spendingCardLabel}
              value={formatMoney(overview.spending_cents)}
              subtext={spendingSubtext}
              trend={
                overview.spending_delta_pct !== null
                  ? {
                      label: formatPct(overview.spending_delta_pct, true),
                      tone: overview.spending_delta_pct <= 0 ? 'positive' : 'negative',
                    }
                  : undefined
              }
              icon={<ArrowDownRight className="h-4 w-4" />}
              accent="rose"
              onClick={() => openPeriodTransactions('expense', spendingCardLabel)}
              actionHint={`View all expenses for ${overview.date_range_label}`}
            />
            <KpiCard
              label={incomeCardLabel}
              value={formatMoney(overview.income_cents)}
              subtext={incomeSubtext}
              trend={
                overview.income_delta_pct !== null
                  ? {
                      label: formatPct(overview.income_delta_pct, true),
                      tone: overview.income_delta_pct >= 0 ? 'positive' : 'negative',
                    }
                  : undefined
              }
              icon={<ArrowUpRight className="h-4 w-4" />}
              accent="emerald"
              onClick={() => openPeriodTransactions('income', incomeCardLabel)}
              actionHint={`View all income for ${overview.date_range_label}`}
            />
            <KpiCard
              label="Net Cashflow & Savings"
              value={formatMoney(overview.net_savings_cents, { showSign: true })}
              subtext={savingsSubtext}
              trend={{
                label: formatPct(overview.savings_rate_pct),
                tone: overview.net_savings_cents >= 0 ? 'positive' : 'negative',
              }}
              icon={<PiggyBank className="h-4 w-4" />}
              accent="sky"
              onClick={() => openPeriodTransactions('all', 'Net Cashflow')}
              actionHint={`View all cashflow transactions for ${overview.date_range_label}`}
            />
          </div>

          <SavedInvestedCard
            overview={overview}
            isSingleMonth={isSingleMonth}
            onTargetChanged={() => void load()}
            onOpenTaxes={() => onNavigate('taxes')}
          />

          {/* Charts Row */}
          <div className="grid gap-6 lg:grid-cols-3">
            <div
              data-ai-target="dashboard-chart"
              className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-2"
            >
              <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">
                    {chartMode === 'cashflow' ? cashflowChartTitle : netWorthChartTitle}
                  </h2>
                  <p className="text-xs text-slate-500">
                    {chartMode === 'cashflow'
                      ? isSingleMonth
                        ? 'Click another bar to switch months, or click the active month to open its transactions'
                        : 'Internal transfers are excluded • Click any month bar to focus that month'
                      : 'Assets vs. liabilities progression across the selected timeframe'}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() =>
                      chartMode === 'cashflow'
                        ? openPeriodTransactions('all', 'All Cashflow')
                        : onNavigate('networth')
                    }
                    className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-indigo-500 hover:bg-indigo-500/10 hover:text-indigo-400"
                  >
                    {chartMode === 'cashflow' ? 'View Ledger' : 'Manage Accounts'}
                    <ExternalLink className="h-3 w-3" />
                  </button>
                  <div className="flex gap-1 rounded-xl border border-slate-200 p-1 dark:border-slate-800">
                    <button
                      onClick={() =>
                        onChangeViewState((prev) => ({ ...prev, chartMode: 'cashflow' }))
                      }
                      className={`rounded-lg px-2.5 py-1 text-xs font-semibold transition ${
                        chartMode === 'cashflow'
                          ? 'bg-indigo-600 text-white'
                          : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                      }`}
                    >
                      Cashflow
                    </button>
                    <button
                      onClick={() =>
                        onChangeViewState((prev) => ({ ...prev, chartMode: 'networth' }))
                      }
                      className={`rounded-lg px-2.5 py-1 text-xs font-semibold transition ${
                        chartMode === 'networth'
                          ? 'bg-indigo-600 text-white'
                          : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                      }`}
                    >
                      Net Worth
                    </button>
                  </div>
                </div>
              </div>
              {chartMode === 'cashflow' ? (
                <CashflowTrendChart
                  data={overview.monthly_trends}
                  activeMonth={isSingleMonth ? overview.month : undefined}
                  onSelectMonth={handleDrillIntoMonth}
                />
              ) : (
                <NetWorthStackedChart data={overview.net_worth_trend} heightClass="h-72" />
              )}
            </div>

            <div
              data-ai-target="dashboard-categories"
              className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
            >
              <div className="flex items-center justify-between gap-2">
                <h2 className="text-base font-semibold">Category Split</h2>
                <span className="text-[11px] text-slate-500">Click to inspect</span>
              </div>
              <p className="mb-2 text-xs text-slate-500">
                Top spending categories • {overview.date_range_label}
              </p>
              <CategoryDonutChart
                items={overview.spending_by_category}
                emptyLabel={`No spending recorded for ${overview.date_range_label}.`}
                onSelectCategory={openCategoryTransactions}
              />
              <div className="mt-3 space-y-1">
                {overview.spending_by_category.slice(0, 5).map((cat) => (
                  <button
                    key={cat.category_name}
                    type="button"
                    onClick={() => openCategoryTransactions(cat)}
                    title={`View ${cat.category_name} transactions (${overview.date_range_label})`}
                    className="group flex w-full cursor-pointer items-center justify-between rounded-lg px-2 py-1.5 text-left text-xs transition hover:bg-slate-100 dark:hover:bg-slate-800/70"
                  >
                    <span className="flex min-w-0 items-center gap-2 pr-2">
                      <span
                        className="h-2.5 w-2.5 shrink-0 rounded-full"
                        style={{ backgroundColor: cat.color }}
                      />
                      <span className="truncate text-slate-700 group-hover:text-indigo-600 dark:text-slate-300 dark:group-hover:text-indigo-300">
                        {cat.category_name}
                      </span>
                    </span>
                    <span className="flex shrink-0 items-center gap-1 font-mono-num font-medium">
                      {formatMoney(cat.spent_cents)}
                      <span className="text-[11px] text-slate-500">
                        ({formatPct(cat.percent_of_spending)})
                      </span>
                      <ChevronRight className="h-3.5 w-3.5 text-slate-400 opacity-0 transition group-hover:translate-x-0.5 group-hover:text-indigo-400 group-hover:opacity-100" />
                    </span>
                  </button>
                ))}
              </div>
            </div>
          </div>

          <TimeframeBreakdownTable
            summaries={overview.timeframe_summaries}
            activeTimeframe={overview.timeframe}
            onSelectRow={handleSelectSummaryRow}
            onOpenTransactions={openSummaryTransactions}
          />

          {/* Budgets + Merchants + Bills */}
          <div className="grid gap-6 lg:grid-cols-3">
            <CategoryBudgetsCard
              overview={overview}
              isSingleMonth={isSingleMonth}
              isShortCustom={isShortCustom}
              isMultiMonth={isMultiMonth}
              onSelectCategory={openCategoryTransactions}
              onEditBudgets={() => onOpenBudgets(isSingleMonth ? viewState.month : undefined)}
            />

            {/* Right column: Top Merchants + Bills Watch */}
            <div className="space-y-6">
              <div
                data-ai-target="dashboard-merchants"
                className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
              >
                <div className="mb-3 flex items-center justify-between gap-2">
                  <h2 className="text-base font-semibold">Top Merchants</h2>
                  <span className="text-[11px] text-slate-500">{overview.date_range_label}</span>
                </div>
                {overview.top_merchants.length === 0 ? (
                  <p className="text-xs text-slate-500">
                    No merchants recorded for {overview.date_range_label}.
                  </p>
                ) : (
                  <div className="space-y-1">
                    {overview.top_merchants.slice(0, 6).map((m) => (
                      <button
                        key={m.merchant}
                        type="button"
                        onClick={() => openMerchantTransactions(m)}
                        title={`View transactions from ${m.merchant} (${overview.date_range_label})`}
                        className="group flex w-full cursor-pointer items-center justify-between rounded-xl px-2 py-1.5 text-left text-xs transition hover:bg-slate-100 dark:hover:bg-slate-800/70"
                      >
                        <div className="min-w-0 pr-2">
                          <div className="truncate font-medium group-hover:text-indigo-600 dark:group-hover:text-indigo-300">
                            {m.merchant}
                          </div>
                          <div className="text-[11px] text-slate-500">
                            {m.transaction_count} txn{m.transaction_count > 1 ? 's' : ''}
                          </div>
                        </div>
                        <span className="flex shrink-0 items-center gap-1 font-mono-num font-semibold">
                          {formatMoney(m.spent_cents)}
                          <ChevronRight className="h-3.5 w-3.5 text-slate-400 opacity-0 transition group-hover:translate-x-0.5 group-hover:text-indigo-400 group-hover:opacity-100" />
                        </span>
                      </button>
                    ))}
                  </div>
                )}
              </div>

              <div
                data-ai-target="dashboard-bills"
                className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
              >
                <div className="mb-3 flex items-center justify-between">
                  <h2 className="text-base font-semibold">
                    {isSingleMonth
                      ? 'Recurring Bills'
                      : `Bills · ${formatShortMonth(overview.bills_month)}`}
                  </h2>
                  <button
                    onClick={() => onOpenBills(overview.bills_month)}
                    className="text-xs font-medium text-indigo-500 hover:text-indigo-400"
                  >
                    Manage
                  </button>
                </div>
                {overview.bills.length === 0 ? (
                  <p className="text-xs text-slate-500">No recurring bills tracked yet.</p>
                ) : (
                  (() => {
                    const rank = (s: BillStatusItem['status']) =>
                      s === 'overdue'
                        ? 0
                        : s === 'awaiting'
                          ? 1
                          : s === 'upcoming'
                            ? 2
                            : s === 'paid'
                              ? 3
                              : 4;
                    const dueThisMonth = overview.bills
                      .filter((b) => b.is_due_in_period)
                      .sort((a, b) => rank(a.status) - rank(b.status) || a.due_date.localeCompare(b.due_date));
                    const offCycle = overview.bills.filter((b) => !b.is_due_in_period);
                    const displayed = (dueThisMonth.length > 0 ? dueThisMonth : overview.bills).slice(0, 6);
                    return (
                      <div className="space-y-1.5">
                        {displayed.map((b) => {
                          const statusLabel =
                            b.status === 'awaiting'
                              ? 'awaiting stmt'
                              : b.status === 'not_due'
                                ? b.cycle_paid
                                  ? 'paid for cycle'
                                  : 'off-cycle'
                                : b.status;
                          return (
                            <div
                              key={b.bill.id}
                              onClick={() => onOpenBills(overview.bills_month)}
                              role="button"
                              tabIndex={0}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter' || e.key === ' ') {
                                  e.preventDefault();
                                  onOpenBills(overview.bills_month);
                                }
                              }}
                              className="group flex cursor-pointer items-center justify-between gap-2 rounded-xl px-2 py-1.5 text-xs transition hover:bg-slate-100 dark:hover:bg-slate-800/70"
                            >
                              <div className="min-w-0 pr-1">
                                <div className="flex items-center gap-1.5 font-medium">
                                  <span className="truncate group-hover:text-indigo-600 dark:group-hover:text-indigo-300">
                                    {b.bill.name}
                                  </span>
                                  {b.bill.frequency !== 'monthly' && (
                                    <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 text-[9px] font-semibold capitalize text-indigo-400">
                                      {b.bill.frequency === 'semiannual' ? '6-mo' : b.bill.frequency}
                                    </span>
                                  )}
                                  {b.is_anomaly && (
                                    <span
                                      title="Higher than trailing 6-month average"
                                      className="inline-flex items-center gap-0.5 rounded-full bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-amber-500"
                                    >
                                      <AlertTriangle className="h-3 w-3" />
                                      +{b.drift_pct?.toFixed(0)}%
                                    </span>
                                  )}
                                </div>
                                <div className="text-[11px] text-slate-500">
                                  {b.is_due_in_period ? `Due ${b.due_date}` : `Next ${b.due_date}`} •{' '}
                                  <span
                                    className={
                                      b.status === 'paid' || (b.status === 'not_due' && b.cycle_paid)
                                        ? 'text-emerald-500'
                                        : b.status === 'overdue'
                                          ? 'text-rose-500'
                                          : b.status === 'awaiting'
                                            ? 'text-amber-500'
                                            : 'text-slate-400'
                                    }
                                  >
                                    {statusLabel}
                                  </span>
                                </div>
                              </div>
                              <div className="flex shrink-0 items-center gap-2">
                                {b.is_due_in_period && b.status !== 'paid' && (
                                  <button
                                    type="button"
                                    disabled={payingBillId === b.bill.id}
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      void handleMarkBillPaid(b);
                                    }}
                                    title={`Mark ${b.bill.name} as paid for ${overview.bills_month}`}
                                    className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2 py-1 text-[10px] font-semibold text-emerald-600 transition hover:bg-emerald-500/20 disabled:opacity-50 dark:text-emerald-400"
                                  >
                                    <Check className="h-3 w-3" />
                                    {payingBillId === b.bill.id ? '…' : 'Paid'}
                                  </button>
                                )}
                                <div className="text-right font-mono-num">
                                  <span
                                    className={`font-semibold ${
                                      b.offset_amount_cents > 0 && b.net_amount_cents === 0
                                        ? 'text-emerald-500'
                                        : ''
                                    }`}
                                  >
                                    {formatMoney(b.net_amount_cents)}
                                  </span>
                                  {b.offset_amount_cents > 0 && (
                                    <div className="text-[10px] text-slate-500 line-through">
                                      {formatMoney(b.actual_amount_cents)}
                                    </div>
                                  )}
                                </div>
                              </div>
                            </div>
                          );
                        })}
                        {offCycle.length > 0 && dueThisMonth.length > 0 && (
                          <div className="border-t border-slate-200/70 px-2 pt-2 text-[11px] text-slate-500 dark:border-slate-800">
                            +{offCycle.length} off-cycle recurring bill
                            {offCycle.length === 1 ? '' : 's'} (not due in{' '}
                            {formatShortMonth(overview.bills_month)})
                          </div>
                        )}
                      </div>
                    );
                  })()
                )}
              </div>
            </div>
          </div>

          <AiInsightsCard
            aiStatus={aiStatus}
            timeframeLabel={overview.timeframe_label}
            insights={insights}
            loadingInsights={loadingInsights}
            onGenerateInsights={handleGenerateInsights}
            onConfigureAi={() => onNavigate('settings')}
          />
        </div>
      )}
    </div>
  );
}
