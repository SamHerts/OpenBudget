import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, HelpCircle, Settings2, Sparkles } from 'lucide-react';
import { api } from '../lib/api';
import { currentMonthKey, formatMoney, formatMonthLabel, shiftMonthKey } from '../lib/format';
import type {
  BudgetCategoryMonth,
  BudgetMonthResponse,
  BudgetsViewIntent,
  SettingsTabKey,
  TransactionsFilterIntent,
  UpdateCategoryPayload,
} from '../lib/types';
import { BudgetBar, BudgetCategoryRow, StatusPill } from '../components/budgets/BudgetCategoryRow';
import { categoryStatus, monthProgress, type BudgetStatus } from '../components/budgets/budgetStatus';
import { SuggestBudgetsModal } from '../components/budgets/SuggestBudgetsModal';

type RowFilter = 'all' | 'attention';
type RowSort = 'default' | 'used' | 'remaining';

interface BudgetsPageProps {
  viewIntent?: BudgetsViewIntent | null;
  intentVersion?: number;
  onOpenTransactions: (intent: TransactionsFilterIntent) => void;
  onOpenSettings: (tab: SettingsTabKey) => void;
}

const card =
  'rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80';

export function BudgetsPage({
  viewIntent,
  intentVersion = 0,
  onOpenTransactions,
  onOpenSettings,
}: BudgetsPageProps) {
  const [month, setMonth] = useState(viewIntent?.month ?? currentMonthKey());
  const [data, setData] = useState<BudgetMonthResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [filter, setFilter] = useState<RowFilter>('all');
  const [sort, setSort] = useState<RowSort>('default');
  const [suggestOpen, setSuggestOpen] = useState(false);
  const [showAllUnbudgeted, setShowAllUnbudgeted] = useState(false);
  const requestSeq = useRef(0);

  useEffect(() => {
    setMonth(viewIntent?.month ?? currentMonthKey());
  }, [viewIntent, intentVersion]);

  const load = useCallback(async () => {
    const seq = ++requestSeq.current;
    setLoading(true);
    try {
      const res = await api.getBudgetMonth(month);
      if (seq !== requestSeq.current) return;
      setData(res);
      setError(null);
    } catch (err) {
      if (seq !== requestSeq.current) return;
      setError(err instanceof Error ? err.message : 'Failed loading budgets');
    } finally {
      if (seq === requestSeq.current) setLoading(false);
    }
  }, [month]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleUpdate = useCallback(
    async (id: string, patch: UpdateCategoryPayload) => {
      setError(null);
      try {
        await api.updateCategory(id, patch);
        await load();
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed updating budget');
      }
    },
    [load]
  );

  const monthLabel = formatMonthLabel(month);

  const openCategoryTransactions = useCallback(
    (cat: BudgetCategoryMonth | null) => {
      onOpenTransactions({
        categoryId: cat ? cat.category_id : '__uncategorized__',
        month,
        contextTitle: `${cat ? cat.category_name : 'Uncategorized'} • ${monthLabel}`,
        contextSubtitle: cat?.available_cents != null
          ? `${formatMoney(cat.spent_cents)} of ${formatMoney(cat.available_cents)} budget`
          : undefined,
        returnTo: 'budgets',
        returnLabel: 'Budgets',
      });
    },
    [month, monthLabel, onOpenTransactions]
  );

  const { budgeted, unbudgeted, attentionCount } = useMemo(() => {
    if (!data) return { budgeted: [], unbudgeted: [], attentionCount: 0 };
    const withStatus = data.categories.map((c) => ({ c, status: categoryStatus(c, data) }));
    const needsAttention = (s: BudgetStatus) => s === 'over' || s === 'ahead';
    let b = withStatus.filter((x) => x.c.available_cents !== null);
    const attention = b.filter((x) => needsAttention(x.status)).length;
    if (filter === 'attention') b = b.filter((x) => needsAttention(x.status));
    if (sort === 'used') {
      const used = (c: BudgetCategoryMonth) =>
        c.available_cents && c.available_cents > 0 ? c.spent_cents / c.available_cents : Infinity;
      b = [...b].sort((x, y) => used(y.c) - used(x.c));
    } else if (sort === 'remaining') {
      b = [...b].sort((x, y) => (x.c.remaining_cents ?? 0) - (y.c.remaining_cents ?? 0));
    }
    const u = withStatus
      .filter((x) => x.c.available_cents === null)
      .sort((x, y) => y.c.spent_cents - x.c.spent_cents || y.c.avg_prior_cents - x.c.avg_prior_cents);
    return { budgeted: b.map((x) => x.c), unbudgeted: u.map((x) => x.c), attentionCount: attention };
  }, [data, filter, sort]);

  const visibleUnbudgeted = showAllUnbudgeted
    ? unbudgeted
    : unbudgeted.filter((c) => c.spent_cents > 0 || c.avg_prior_cents > 0);
  const hiddenUnbudgeted = unbudgeted.length - visibleUnbudgeted.length;

  const isThisMonth = month === currentMonthKey();

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Budgets</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Monthly spending limits per category, with pacing and rollover
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center rounded-xl border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900">
            <button
              type="button"
              onClick={() => setMonth((m) => shiftMonthKey(m, -1))}
              aria-label="Previous month"
              className="rounded-l-xl px-2 py-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <span className="min-w-32 px-2 text-center text-sm font-semibold">{monthLabel}</span>
            <button
              type="button"
              onClick={() => setMonth((m) => shiftMonthKey(m, 1))}
              aria-label="Next month"
              className="rounded-r-xl px-2 py-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
          {!isThisMonth && (
            <button
              type="button"
              onClick={() => setMonth(currentMonthKey())}
              className="rounded-xl px-3 py-1.5 text-xs font-semibold text-indigo-500 hover:bg-indigo-500/10"
            >
              This month
            </button>
          )}
          <button
            type="button"
            onClick={() => setSuggestOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-xl border border-indigo-500/35 bg-indigo-500/10 px-3 py-1.5 text-xs font-semibold text-indigo-600 hover:bg-indigo-500/20 dark:text-indigo-300"
          >
            <Sparkles className="h-3.5 w-3.5" />
            Suggest from history
          </button>
          <button
            type="button"
            onClick={() => onOpenSettings('categories')}
            title="Add, rename or recolor categories in Settings"
            className="inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <Settings2 className="h-3.5 w-3.5" />
            Categories
          </button>
        </div>
      </div>

      {notice && (
        <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-600 dark:text-emerald-400">
          {notice}
        </div>
      )}
      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-400">
          {error}
        </div>
      )}

      {!data ? (
        <div className={`${card} text-sm text-slate-500`}>{loading ? 'Loading budgets…' : 'No data.'}</div>
      ) : (
        <div className={`space-y-6 transition-opacity ${loading ? 'opacity-60' : ''}`}>
          <BudgetSummary data={data} onOpenUncategorized={() => openCategoryTransactions(null)} />

          {/* Budgeted categories */}
          <div className={card}>
            <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="text-base font-semibold">Budgeted categories</h2>
                <p className="text-xs text-slate-500">
                  Edit a budget inline • the tick on each bar marks an even pace for today • open a row for rollover
                </p>
              </div>
              <div className="flex items-center gap-2 text-[11px]">
                <div className="flex rounded-xl border border-slate-200 p-0.5 dark:border-slate-800">
                  {(
                    [
                      ['all', 'All'],
                      ['attention', `Needs attention${attentionCount ? ` (${attentionCount})` : ''}`],
                    ] as const
                  ).map(([k, label]) => (
                    <button
                      key={k}
                      type="button"
                      onClick={() => setFilter(k)}
                      className={`rounded-lg px-2 py-1 font-semibold transition ${
                        filter === k
                          ? 'bg-indigo-600 text-white'
                          : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <select
                  value={sort}
                  onChange={(e) => setSort(e.target.value as RowSort)}
                  aria-label="Sort categories"
                  className="rounded-xl border border-slate-200 bg-white px-2 py-1.5 font-semibold dark:border-slate-800 dark:bg-slate-950"
                >
                  <option value="default">Default order</option>
                  <option value="used">Most used</option>
                  <option value="remaining">Least remaining</option>
                </select>
              </div>
            </div>

            <div className="hidden grid-cols-[minmax(0,1.3fr)_132px_120px_minmax(0,1.6fr)_24px] gap-x-4 px-3 pb-1 text-[10px] font-semibold uppercase tracking-wide text-slate-400 lg:grid">
              <span>Category</span>
              <span>Last 12 months</span>
              <span>Monthly budget</span>
              <span>Spent this month</span>
              <span />
            </div>

            {budgeted.length === 0 ? (
              <p className="px-3 py-6 text-center text-sm text-slate-500">
                {filter === 'attention'
                  ? 'Everything is on track.'
                  : 'No budgets yet. Set one below or use “Suggest from history”.'}
              </p>
            ) : (
              <div className="divide-y divide-slate-100 dark:divide-slate-800/60">
                {budgeted.map((c) => (
                  <BudgetCategoryRow
                    key={c.category_id}
                    cat={c}
                    month={data}
                    onUpdate={handleUpdate}
                    onOpenTransactions={openCategoryTransactions}
                  />
                ))}
              </div>
            )}
          </div>

          {/* Unbudgeted categories */}
          {unbudgeted.length > 0 && (
            <div className={card}>
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">Not budgeted</h2>
                  <p className="text-xs text-slate-500">
                    {formatMoney(data.unbudgeted_spent_cents)} spent here in {monthLabel}. Type an amount to start budgeting a category.
                  </p>
                </div>
                {hiddenUnbudgeted > 0 || showAllUnbudgeted ? (
                  <button
                    type="button"
                    onClick={() => setShowAllUnbudgeted((x) => !x)}
                    className="text-[11px] font-semibold text-indigo-500 hover:underline"
                  >
                    {showAllUnbudgeted ? 'Hide inactive' : `Show ${hiddenUnbudgeted} inactive`}
                  </button>
                ) : null}
              </div>
              <div className="divide-y divide-slate-100 dark:divide-slate-800/60">
                {visibleUnbudgeted.map((c) => (
                  <BudgetCategoryRow
                    key={c.category_id}
                    cat={c}
                    month={data}
                    onUpdate={handleUpdate}
                    onOpenTransactions={openCategoryTransactions}
                  />
                ))}
                {visibleUnbudgeted.length === 0 && (
                  <p className="px-3 py-3 text-xs text-slate-500">No recent spending in unbudgeted categories.</p>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      <SuggestBudgetsModal
        open={suggestOpen}
        onClose={() => setSuggestOpen(false)}
        onApplied={async (msg) => {
          setNotice(msg);
          await load();
        }}
      />
    </div>
  );
}

function BudgetSummary({
  data,
  onOpenUncategorized,
}: {
  data: BudgetMonthResponse;
  onOpenUncategorized: () => void;
}) {
  const available = data.total_available_cents;
  const spent = data.budgeted_spent_cents;
  const remaining = available - spent;
  const progress = monthProgress(data);
  const daysLeft = data.days_in_month - data.days_elapsed;
  const overall = categoryStatus({ available_cents: available, spent_cents: spent }, data);
  const income = data.avg_prior_income_cents;
  const incomeShare = income > 0 ? (data.total_budget_cents / income) * 100 : null;
  const outside = data.unbudgeted_spent_cents + data.uncategorized_spent_cents;

  return (
    <div data-ai-target="budgets-summary" className="grid gap-4 lg:grid-cols-4">
      {/* Headline */}
      <div className={`${card} lg:col-span-2`}>
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="text-xs font-medium text-slate-500">
              {data.is_future_month ? 'Planned for' : 'Spent in budgeted categories'} • {formatMonthLabel(data.month)}
            </div>
            <div className="mt-1 font-mono-num text-2xl font-bold">
              {data.is_future_month ? formatMoney(available) : formatMoney(spent)}
              {!data.is_future_month && (
                <span className="text-base font-medium text-slate-400"> / {formatMoney(available)}</span>
              )}
            </div>
          </div>
          {available > 0 && <StatusPill status={overall} />}
        </div>
        {available > 0 && !data.is_future_month && (
          <div className="mt-3">
            <BudgetBar
              spent={spent}
              available={available}
              pace={data.is_current_month ? progress : null}
              status={overall}
            />
          </div>
        )}
        <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-slate-500">
          {!data.is_future_month && (
            <span className={remaining < 0 ? 'font-semibold text-rose-500' : ''}>
              {remaining < 0 ? `${formatMoney(-remaining)} over` : `${formatMoney(remaining)} left`}
            </span>
          )}
          {data.is_current_month && daysLeft > 0 && (
            <span>
              {daysLeft} day{daysLeft === 1 ? '' : 's'} to go
              {remaining > 0 && ` • ~${formatMoney(Math.floor(remaining / daysLeft))}/day`}
            </span>
          )}
          {data.total_rollover_cents !== 0 && (
            <span>
              incl. {data.total_rollover_cents > 0 ? '+' : '−'}
              {formatMoney(Math.abs(data.total_rollover_cents))} rolled over
            </span>
          )}
        </div>
      </div>

      {/* Budget vs income */}
      <div className={card}>
        <div className="text-xs font-medium text-slate-500">Monthly budget vs. typical income</div>
        <div className="mt-1 font-mono-num text-xl font-bold">{formatMoney(data.total_budget_cents)}</div>
        <div className="mt-1 text-xs text-slate-500">
          {incomeShare !== null ? (
            <>
              {incomeShare.toFixed(0)}% of {formatMoney(income)}/mo income (6-mo avg)
            </>
          ) : (
            'No prior income to compare'
          )}
        </div>
        {income > 0 && (
          <div className="mt-2 text-[11px] text-slate-400">
            Typical total spending {formatMoney(data.avg_prior_spent_cents)}/mo
          </div>
        )}
      </div>

      {/* Outside the budget */}
      <div className={card}>
        <div className="text-xs font-medium text-slate-500">Spent outside your budgets</div>
        <div className="mt-1 font-mono-num text-xl font-bold">{formatMoney(outside)}</div>
        <div className="mt-1 space-y-0.5 text-xs text-slate-500">
          <div>{formatMoney(data.unbudgeted_spent_cents)} in categories without a budget</div>
          {data.uncategorized_spent_cents > 0 && (
            <button
              type="button"
              onClick={onOpenUncategorized}
              className="inline-flex items-center gap-1 text-left font-medium text-amber-600 hover:underline dark:text-amber-400"
            >
              <HelpCircle className="h-3 w-3" />
              {formatMoney(data.uncategorized_spent_cents)} uncategorized: review
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
