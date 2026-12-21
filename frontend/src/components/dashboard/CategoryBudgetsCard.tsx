import { useState } from 'react';
import { ChevronRight, Repeat, Target } from 'lucide-react';
import { formatMoney, formatPct } from '../../lib/format';
import type { CategorySpendItem, MonthlyDashboardOverview } from '../../lib/types';

interface CategoryBudgetsCardProps {
  overview: MonthlyDashboardOverview;
  isSingleMonth: boolean;
  isShortCustom: boolean;
  isMultiMonth: boolean;
  onSelectCategory: (cat: CategorySpendItem) => void;
  onEditBudgets: () => void;
}

export function CategoryBudgetsCard({
  overview,
  isSingleMonth,
  isShortCustom,
  isMultiMonth,
  onSelectCategory,
  onEditBudgets,
}: CategoryBudgetsCardProps) {
  const [displayMode, setDisplayMode] = useState<'period' | 'monthly'>('period');
  const activeMode = isMultiMonth ? displayMode : 'period';

  return (
    <div
      data-ai-target="dashboard-budgets"
      className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-2"
    >
      <div className="mb-4 flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 className="text-base font-semibold">
            {isSingleMonth
              ? 'Spending vs. Monthly Budgets'
              : activeMode === 'monthly'
                ? `Monthly Avg vs. Monthly Budgets (${overview.timeframe_label})`
                : `Spending vs. Budgets (${overview.timeframe_label})`}
          </h2>
          <p className="text-xs text-slate-500">
            {isSingleMonth
              ? 'Click any category to inspect its transactions'
              : isShortCustom
                ? `Prorated to ${overview.day_count} days (monthly target shown per row) • Click any category for transactions`
                : activeMode === 'monthly'
                  ? `Average monthly spend across ${overview.active_month_count || overview.month_count} active mo vs. monthly budgets`
                  : `Period totals scaled to ${overview.active_month_count || overview.month_count} active mo • Monthly avg & budget shown per row`}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {isMultiMonth && (
            <div className="flex rounded-xl border border-slate-200 p-0.5 text-[11px] dark:border-slate-800">
              <button
                type="button"
                onClick={() => setDisplayMode('period')}
                className={`rounded-lg px-2 py-1 font-semibold transition ${
                  activeMode === 'period'
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                }`}
              >
                Period
              </button>
              <button
                type="button"
                onClick={() => setDisplayMode('monthly')}
                className={`rounded-lg px-2 py-1 font-semibold transition ${
                  activeMode === 'monthly'
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                }`}
              >
                Monthly
              </button>
            </div>
          )}
          <button
            type="button"
            onClick={onEditBudgets}
            className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs font-medium text-indigo-500 hover:bg-indigo-500/10 hover:text-indigo-400"
          >
            <Target className="h-3 w-3" />
            Open Budgets
          </button>
        </div>
      </div>

      {overview.spending_by_category.length === 0 ? (
        <p className="text-sm text-slate-500">
          No categorized expenses for {overview.date_range_label}.
        </p>
      ) : (
        <div className="space-y-1.5">
          {overview.spending_by_category.map((cat) => {
            const primarySpent =
              activeMode === 'monthly' ? cat.avg_monthly_spent_cents : cat.spent_cents;
            const primaryBudget =
              activeMode === 'monthly' ? cat.monthly_budget_cents : cat.budget_cents;

            const pctBudget =
              primaryBudget && primaryBudget > 0 ? (primarySpent / primaryBudget) * 100 : null;
            const over = pctBudget !== null && pctBudget > 100;
            const monthlyOver =
              cat.monthly_budget_cents !== null &&
              cat.monthly_budget_cents > 0 &&
              cat.avg_monthly_spent_cents > cat.monthly_budget_cents;

            return (
              <button
                key={cat.category_name}
                type="button"
                onClick={() => onSelectCategory(cat)}
                title={`View ${cat.transaction_count} ${cat.category_name} transaction(s) in ${overview.date_range_label}`}
                className="group block w-full cursor-pointer rounded-xl px-2.5 py-2 text-left transition hover:bg-slate-100/80 dark:hover:bg-slate-800/60"
              >
                <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2 text-xs">
                  <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5 font-medium">
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-full"
                      style={{ backgroundColor: cat.color }}
                    />
                    <span className="group-hover:text-indigo-600 dark:group-hover:text-indigo-300">
                      {cat.category_name}
                    </span>
                    <span className="text-slate-400">({cat.transaction_count})</span>
                    {isMultiMonth && activeMode === 'period' && (
                      <span className="font-mono-num text-[11px] font-normal text-slate-500">
                        •{' '}
                        <span className={monthlyOver ? 'text-rose-500/90' : ''}>
                          avg {formatMoney(cat.avg_monthly_spent_cents)}
                        </span>
                        {cat.monthly_budget_cents ? (
                          <span> / {formatMoney(cat.monthly_budget_cents)} mo</span>
                        ) : (
                          <span>/mo</span>
                        )}
                      </span>
                    )}
                    {isMultiMonth && activeMode === 'monthly' && (
                      <span className="font-mono-num text-[11px] font-normal text-slate-500">
                        • total {formatMoney(cat.spent_cents)}
                        {cat.budget_cents ? ` / ${formatMoney(cat.budget_cents)}` : ''}
                      </span>
                    )}
                    {isSingleMonth && cat.rollover_cents ? (
                      <span
                        title={`${formatMoney(cat.monthly_budget_cents ?? 0)} budget ${cat.rollover_cents > 0 ? '+' : '−'} ${formatMoney(Math.abs(cat.rollover_cents))} rolled over`}
                        className="inline-flex items-center gap-0.5 font-mono-num text-[11px] font-normal text-indigo-500"
                      >
                        <Repeat className="h-3 w-3" />
                        {cat.rollover_cents > 0 ? '+' : '−'}
                        {formatMoney(Math.abs(cat.rollover_cents))}
                      </span>
                    ) : null}
                    {isShortCustom && cat.monthly_budget_cents && (
                      <span className="font-mono-num text-[11px] font-normal text-slate-500">
                        • {formatMoney(cat.monthly_budget_cents)}/mo budget
                      </span>
                    )}
                  </span>
                  <span className="flex items-center gap-1.5 font-mono-num">
                    <span>
                      <strong className={over ? 'text-rose-500' : ''}>
                        {formatMoney(primarySpent)}
                      </strong>
                      {primaryBudget ? (
                        <span className="text-slate-500">
                          {' '}
                          / {formatMoney(primaryBudget)}
                          {activeMode === 'monthly' ? '/mo' : ''}
                        </span>
                      ) : (
                        <span className="text-slate-500">
                          {activeMode === 'monthly'
                            ? '/mo'
                            : ` (${formatPct(cat.percent_of_spending)})`}
                        </span>
                      )}
                    </span>
                    <ChevronRight className="h-3.5 w-3.5 text-slate-400 transition group-hover:translate-x-0.5 group-hover:text-indigo-400" />
                  </span>
                </div>
                <div className="h-2 w-full overflow-hidden rounded-full bg-slate-100 dark:bg-slate-800">
                  <div
                    className="h-full rounded-full transition-all"
                    style={{
                      width: `${Math.min(pctBudget ?? cat.percent_of_spending, 100)}%`,
                      backgroundColor: over ? '#f43f5e' : cat.color,
                    }}
                  />
                </div>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
