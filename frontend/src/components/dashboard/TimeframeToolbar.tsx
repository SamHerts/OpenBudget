import { Calendar, ChevronLeft, ChevronRight, RotateCcw } from 'lucide-react';
import { formatMonthLabel, formatShortMonth, shiftMonthKey } from '../../lib/format';
import type {
  MonthlyDashboardOverview,
  OverviewTimeframe,
  OverviewViewState,
} from '../../lib/types';

const TIMEFRAME_OPTIONS: { key: OverviewTimeframe; label: string; title: string }[] = [
  { key: 'month', label: '1M', title: 'Single month view' },
  { key: '3m', label: '3M', title: 'Trailing 3 months' },
  { key: '6m', label: '6M', title: 'Trailing 6 months' },
  { key: 'ytd', label: 'YTD', title: 'Year to date (or full prior year)' },
  { key: '12m', label: '12M', title: 'Trailing 12 months' },
  { key: 'all', label: 'All', title: 'All-time ledger history' },
  { key: 'custom', label: 'Custom', title: 'Custom date range' },
];

interface TimeframeToolbarProps {
  viewState: OverviewViewState;
  overview: MonthlyDashboardOverview | null;
  todayMonth: string;
  currentYear: number;
  onChangeViewState: (updater: (prev: OverviewViewState) => OverviewViewState) => void;
  onSelectTimeframe: (next: OverviewTimeframe) => void;
}

export function TimeframeToolbar({
  viewState,
  overview,
  todayMonth,
  currentYear,
  onChangeViewState,
  onSelectTimeframe,
}: TimeframeToolbarProps) {
  const { timeframe, month, ytdYear, customStart, customEnd } = viewState;
  const showResetToCurrent =
    (timeframe === 'month' || timeframe === '3m' || timeframe === '6m' || timeframe === '12m') &&
    month !== todayMonth;

  return (
    <div className="flex flex-wrap items-start justify-between gap-4">
      <div className="min-w-[260px] flex-1">
        <div className="flex flex-wrap items-center gap-2.5">
          <h1 className="text-2xl font-bold tracking-tight">Financial Overview</h1>
          {overview && (
            <span className="inline-flex items-center gap-1.5 rounded-full border border-indigo-500/25 bg-indigo-500/10 px-2.5 py-0.5 text-xs font-medium text-indigo-600 dark:text-indigo-300">
              <Calendar className="h-3 w-3" />
              {overview.date_range_label}
              {overview.month_count > 1 && (
                <span className="text-indigo-400/80">• {overview.month_count} mo</span>
              )}
            </span>
          )}
        </div>
        <p className="mt-0.5 text-sm text-slate-500 dark:text-slate-400">
          Click any KPI card, category, merchant, or chart bar to drill into the underlying
          transactions
        </p>
      </div>

      <div className="ml-auto flex flex-wrap items-center justify-end gap-2">
        {showResetToCurrent && (
          <button
            onClick={() => onChangeViewState((prev) => ({ ...prev, month: todayMonth }))}
            title="Jump back to current month"
            className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-xl border border-slate-200 bg-white px-2.5 py-2 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            Current
          </button>
        )}

        {/* Timeframe Preset Selector */}
        <div
          role="tablist"
          aria-label="Overview timeframe"
          className="flex shrink-0 items-center gap-0.5 rounded-xl border border-slate-200 bg-white p-1 dark:border-slate-800 dark:bg-slate-900"
        >
          {TIMEFRAME_OPTIONS.map((opt) => {
            const active = timeframe === opt.key;
            return (
              <button
                key={opt.key}
                role="tab"
                aria-selected={active}
                title={opt.title}
                onClick={() => onSelectTimeframe(opt.key)}
                className={`rounded-lg px-2.5 py-1.5 text-xs font-semibold transition ${
                  active
                    ? 'bg-indigo-600 text-white shadow-xs'
                    : 'text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100'
                }`}
              >
                {opt.label}
              </button>
            );
          })}
        </div>

        {/* Contextual Date Stepper / Range Controls */}
        {(timeframe === 'month' ||
          timeframe === '3m' ||
          timeframe === '6m' ||
          timeframe === '12m') && (
          <div className="flex shrink-0 items-center rounded-xl border border-slate-200 bg-white p-1 dark:border-slate-800 dark:bg-slate-900">
            <button
              onClick={() =>
                onChangeViewState((prev) => ({
                  ...prev,
                  month: shiftMonthKey(prev.month, -1),
                }))
              }
              title="Previous month"
              className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <span className="min-w-36 px-2.5 text-center text-xs font-semibold whitespace-nowrap sm:text-sm">
              {timeframe === 'month'
                ? formatMonthLabel(month)
                : (overview?.date_range_label ?? formatShortMonth(month))}
            </span>
            <button
              onClick={() =>
                onChangeViewState((prev) => ({
                  ...prev,
                  month: shiftMonthKey(prev.month, 1),
                }))
              }
              title="Next month"
              className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
        )}

        {timeframe === 'ytd' && (
          <div className="flex shrink-0 items-center rounded-xl border border-slate-200 bg-white p-1 dark:border-slate-800 dark:bg-slate-900">
            <button
              onClick={() =>
                onChangeViewState((prev) => ({ ...prev, ytdYear: prev.ytdYear - 1 }))
              }
              title="Previous year"
              className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <span className="min-w-28 px-3 text-center text-xs font-semibold sm:text-sm">
              {ytdYear === currentYear ? `${ytdYear} YTD` : `${ytdYear} Full Year`}
            </span>
            <button
              onClick={() =>
                onChangeViewState((prev) => ({
                  ...prev,
                  ytdYear: Math.min(currentYear, prev.ytdYear + 1),
                }))
              }
              disabled={ytdYear >= currentYear}
              title="Next year"
              className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 disabled:opacity-30 dark:hover:bg-slate-800"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
        )}

        {timeframe === 'custom' && (
          <div className="flex shrink-0 flex-wrap items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-slate-800 dark:bg-slate-900">
            <input
              type="date"
              aria-label="Start date"
              value={customStart}
              onChange={(e) =>
                onChangeViewState((prev) => ({ ...prev, customStart: e.target.value }))
              }
              className="rounded-lg bg-transparent px-1.5 py-0.5 font-mono-num text-xs outline-none focus:ring-1 focus:ring-indigo-500"
            />
            <span className="text-slate-400">to</span>
            <input
              type="date"
              aria-label="End date"
              value={customEnd}
              onChange={(e) =>
                onChangeViewState((prev) => ({ ...prev, customEnd: e.target.value }))
              }
              className="rounded-lg bg-transparent px-1.5 py-0.5 font-mono-num text-xs outline-none focus:ring-1 focus:ring-indigo-500"
            />
          </div>
        )}
      </div>
    </div>
  );
}
