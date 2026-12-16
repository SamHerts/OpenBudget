import { CalendarRange, ExternalLink } from 'lucide-react';
import { formatMoney, formatPct } from '../../lib/format';
import type { OverviewTimeframe, TimeframeSummaryItem } from '../../lib/types';

interface TimeframeBreakdownTableProps {
  summaries: TimeframeSummaryItem[];
  activeTimeframe: OverviewTimeframe;
  onSelectRow: (key: Exclude<OverviewTimeframe, 'custom'>) => void;
  onOpenTransactions: (row: TimeframeSummaryItem) => void;
}

export function TimeframeBreakdownTable({
  summaries,
  activeTimeframe,
  onSelectRow,
  onOpenTransactions,
}: TimeframeBreakdownTableProps) {
  if (summaries.length === 0) return null;

  return (
    <div
      data-ai-target="dashboard-timeframes"
      className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
    >
      <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-xl bg-indigo-500/10 text-indigo-500 dark:text-indigo-400">
            <CalendarRange className="h-4 w-4" />
          </div>
          <div>
            <h2 className="text-base font-semibold">Timeframe Breakdown</h2>
            <p className="text-xs text-slate-500">
              Click a row to switch the Overview horizon, or use the ledger icon to view its
              transactions
            </p>
          </div>
        </div>
      </div>

      <div className="overflow-x-auto">
        <table className="w-full min-w-[720px] text-left text-xs">
          <thead>
            <tr className="border-b border-slate-200 text-[11px] uppercase tracking-wider text-slate-500 dark:border-slate-800">
              <th className="pb-2.5 pr-4 font-medium">Horizon</th>
              <th className="pb-2.5 px-3 text-right font-medium">Income</th>
              <th className="pb-2.5 px-3 text-right font-medium">Spending</th>
              <th className="pb-2.5 px-3 text-right font-medium">Avg / Mo Spend</th>
              <th className="pb-2.5 px-3 text-right font-medium">Net Cashflow</th>
              <th className="pb-2.5 px-3 text-right font-medium">Savings Rate</th>
              <th className="pb-2.5 px-3 text-right font-medium">Net Worth Δ</th>
              <th className="w-10 pb-2.5 pl-2 text-right font-medium" />
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800/70">
            {summaries.map((row) => {
              const isActive = activeTimeframe === row.key;
              return (
                <tr
                  key={row.key}
                  onClick={() => onSelectRow(row.key)}
                  className={`group cursor-pointer transition ${
                    isActive
                      ? 'bg-indigo-500/8 dark:bg-indigo-500/12'
                      : 'hover:bg-slate-50 dark:hover:bg-slate-800/40'
                  }`}
                >
                  <td className="py-2.5 pr-4">
                    <div className="flex items-center gap-2">
                      <span
                        className={`h-2 w-2 rounded-full ${
                          isActive ? 'bg-indigo-500' : 'bg-slate-300 dark:bg-slate-700'
                        }`}
                      />
                      <div>
                        <div
                          className={`font-semibold ${
                            isActive
                              ? 'text-indigo-600 dark:text-indigo-300'
                              : 'text-slate-900 dark:text-slate-100'
                          }`}
                        >
                          {row.label}
                        </div>
                        <div className="text-[11px] text-slate-500">
                          {row.date_range_label}
                          {row.month_count > 1 &&
                            row.active_month_count > 0 &&
                            row.active_month_count < row.month_count && (
                              <span> • {row.active_month_count} active mo</span>
                            )}
                        </div>
                      </div>
                    </div>
                  </td>
                  <td className="px-3 py-2.5 text-right font-mono-num font-medium text-emerald-600 dark:text-emerald-400">
                    {formatMoney(row.income_cents)}
                  </td>
                  <td className="px-3 py-2.5 text-right font-mono-num font-medium text-rose-600 dark:text-rose-400">
                    {formatMoney(row.spending_cents)}
                  </td>
                  <td className="px-3 py-2.5 text-right font-mono-num text-slate-600 dark:text-slate-300">
                    {formatMoney(row.avg_monthly_spending_cents)}
                    <span className="text-[10px] text-slate-500">/mo</span>
                  </td>
                  <td
                    className={`px-3 py-2.5 text-right font-mono-num font-semibold ${
                      row.net_savings_cents >= 0
                        ? 'text-emerald-600 dark:text-emerald-400'
                        : 'text-rose-600 dark:text-rose-400'
                    }`}
                  >
                    {formatMoney(row.net_savings_cents, { showSign: true })}
                  </td>
                  <td className="px-3 py-2.5 text-right font-mono-num">
                    <span
                      className={`inline-block rounded-full px-2 py-0.5 text-[11px] font-medium ${
                        row.income_cents === 0
                          ? 'bg-slate-500/10 text-slate-500'
                          : row.net_savings_cents >= 0
                            ? 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400'
                            : 'bg-rose-500/10 text-rose-600 dark:text-rose-400'
                      }`}
                    >
                      {row.income_cents > 0 ? formatPct(row.savings_rate_pct) : '—'}
                    </span>
                  </td>
                  <td className="px-3 py-2.5 text-right font-mono-num font-medium">
                    {row.net_worth_change_cents !== null ? (
                      <span
                        className={
                          row.net_worth_change_cents > 0
                            ? 'text-emerald-600 dark:text-emerald-400'
                            : row.net_worth_change_cents < 0
                              ? 'text-rose-600 dark:text-rose-400'
                              : 'text-slate-400'
                        }
                      >
                        {formatMoney(row.net_worth_change_cents, {
                          showSign: true,
                          compact: true,
                        })}
                        {row.net_worth_change_pct !== null && (
                          <span className="ml-1 text-[10px] opacity-80">
                            ({formatPct(row.net_worth_change_pct, true)})
                          </span>
                        )}
                      </span>
                    ) : (
                      <span className="text-slate-500">—</span>
                    )}
                  </td>
                  <td className="py-2.5 pl-2 text-right">
                    <button
                      type="button"
                      title={`View transactions for ${row.label} (${row.date_range_label})`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onOpenTransactions(row);
                      }}
                      className="rounded-lg p-1.5 text-slate-400 transition hover:bg-indigo-500/15 hover:text-indigo-500 dark:hover:text-indigo-300"
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
