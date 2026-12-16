import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Check, Sparkles, Trash2 } from 'lucide-react';
import { api } from '../../lib/api';
import { formatMoney, formatShortMonth } from '../../lib/format';
import type {
  BudgetNormalizeMethod,
  BudgetSuggestionsResponse,
  Category,
  CategoryBudgetSuggestion,
} from '../../lib/types';
import { NullableMoneyInput } from '../MoneyInput';

function CategoryBudgetCard({
  category,
  suggestion,
  method,
  busy,
  onSaveBudget,
  onNormalizeOne,
  onDelete,
}: {
  category: Category;
  suggestion?: CategoryBudgetSuggestion;
  method: BudgetNormalizeMethod;
  busy: boolean;
  onSaveBudget: (catId: string, cents: number | null) => Promise<void>;
  onNormalizeOne: (catId: string, name: string, targetCents: number) => Promise<void>;
  onDelete: (catId: string) => Promise<void>;
}) {
  const [draftCents, setDraftCents] = useState<number | null>(category.monthly_budget_cents);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraftCents(category.monthly_budget_cents);
  }, [category.monthly_budget_cents]);

  const dirty = draftCents !== category.monthly_budget_cents;

  const commit = async () => {
    if (!dirty) return;
    setSaving(true);
    try {
      await onSaveBudget(category.id, draftCents);
    } finally {
      setSaving(false);
    }
  };

  const suggested = suggestion?.suggested_budget_cents ?? null;
  const alreadyMatches =
    suggested !== null && category.monthly_budget_cents === suggested;
  const deltaCents =
    suggested !== null && category.monthly_budget_cents !== null
      ? suggested - category.monthly_budget_cents
      : null;

  return (
    <div className="flex flex-col justify-between gap-3 rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-center gap-2.5">
          <span
            className="h-3.5 w-3.5 shrink-0 rounded-full"
            style={{ backgroundColor: category.color }}
          />
          <div className="min-w-0">
            <div className="truncate text-xs font-semibold">{category.name}</div>
            <div className="text-[11px] uppercase text-slate-500">{category.kind}</div>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {category.kind === 'expense' && (
            <div
              onBlur={() => void commit()}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void commit();
                }
              }}
            >
              <NullableMoneyInput
                valueCents={draftCents}
                onChangeCents={setDraftCents}
                disabled={saving || busy}
                placeholder="No limit"
                aria-label={`Monthly budget for ${category.name}`}
                className="w-24 rounded-lg border border-slate-300 bg-transparent px-2 py-1 text-right font-mono-num text-xs dark:border-slate-700"
              />
            </div>
          )}
          {category.is_system === 0 && (
            <button
              type="button"
              onClick={() => void onDelete(category.id)}
              title={`Delete custom category "${category.name}"`}
              className="rounded-lg p-1 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>

      {category.kind === 'expense' && suggestion && suggestion.months_evaluated > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200/70 pt-2.5 text-[11px] dark:border-slate-800">
          <div className="space-y-0.5 text-slate-500">
            {suggestion.total_spent_cents > 0 ? (
              <>
                <div className="font-mono-num">
                  <span className={method === 'average' ? 'font-semibold text-slate-700 dark:text-slate-300' : ''}>
                    Avg {formatMoney(suggestion.avg_monthly_cents)}/mo
                  </span>
                  <span> • </span>
                  <span className={method === 'median' ? 'font-semibold text-slate-700 dark:text-slate-300' : ''}>
                    Med {formatMoney(suggestion.median_monthly_cents)}/mo
                  </span>
                </div>
                <div className="text-[10px] text-slate-400">
                  {suggestion.months_with_spend}/{suggestion.months_evaluated} mo active
                  {suggestion.max_monthly_cents > 0
                    ? ` • range ${formatMoney(suggestion.min_monthly_cents)}–${formatMoney(suggestion.max_monthly_cents)}`
                    : ''}
                </div>
              </>
            ) : (
              <div className="text-[11px] text-slate-400">
                No spend in prior {suggestion.months_evaluated} mo
              </div>
            )}
          </div>

          {suggested !== null && (
            alreadyMatches ? (
              <span className="inline-flex items-center gap-1 rounded-lg bg-emerald-500/10 px-2 py-1 text-[10px] font-semibold text-emerald-600 dark:text-emerald-400">
                <Check className="h-3 w-3" />
                Normalized
              </span>
            ) : (
              <button
                type="button"
                disabled={busy || saving}
                onClick={() => void onNormalizeOne(category.id, category.name, suggested)}
                title={`Set ${category.name} monthly budget to ${formatMoney(suggested)} based on prior ${suggestion.months_evaluated} months (${method})`}
                className="inline-flex items-center gap-1 rounded-lg border border-indigo-500/35 bg-indigo-500/10 px-2 py-1 text-[11px] font-semibold text-indigo-600 transition hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
              >
                <Sparkles className="h-3 w-3" />
                <span>Set {formatMoney(suggested)}</span>
                {deltaCents !== null && deltaCents !== 0 && (
                  <span
                    className={`font-mono-num text-[10px] ${
                      deltaCents > 0 ? 'text-amber-500' : 'text-emerald-500'
                    }`}
                  >
                    ({deltaCents > 0 ? '+' : ''}
                    {formatMoney(deltaCents)})
                  </span>
                )}
              </button>
            )
          )}
        </div>
      )}
    </div>
  );
}

interface BudgetsTabProps {
  categories: Category[];
  onReload: () => Promise<void>;
  onNotice: (msg: string | null) => void;
  onError: (msg: string | null) => void;
}

export function BudgetsTab({ categories, onReload, onNotice, onError }: BudgetsTabProps) {
  const [catForm, setCatForm] = useState({
    name: '',
    kind: 'expense',
    color: '#6366f1',
    budget_cents: null as number | null,
  });
  const [submitting, setSubmitting] = useState(false);

  // Normalization controls
  const [lookbackMonths, setLookbackMonths] = useState<number>(6);
  const [method, setMethod] = useState<BudgetNormalizeMethod>('average');
  const [roundToCents, setRoundToCents] = useState<number>(500);
  const [bufferPct, setBufferPct] = useState<number>(0);
  const [suggestionsResp, setSuggestionsResp] = useState<BudgetSuggestionsResponse | null>(null);
  const [loadingSuggestions, setLoadingSuggestions] = useState(false);
  const [normalizingId, setNormalizingId] = useState<string | null>(null);
  const [normalizingAll, setNormalizingAll] = useState(false);

  const loadSuggestions = useCallback(async () => {
    setLoadingSuggestions(true);
    try {
      const res = await api.getBudgetSuggestions({
        months: lookbackMonths,
        method,
        round_to_cents: roundToCents,
        buffer_pct: bufferPct,
      });
      setSuggestionsResp(res);
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed calculating historical budget averages');
    } finally {
      setLoadingSuggestions(false);
    }
  }, [lookbackMonths, method, roundToCents, bufferPct, onError]);

  useEffect(() => {
    void loadSuggestions();
  }, [loadSuggestions, categories]);

  const suggestionById = useMemo(() => {
    const map = new Map<string, CategoryBudgetSuggestion>();
    for (const s of suggestionsResp?.suggestions ?? []) {
      map.set(s.category_id, s);
    }
    return map;
  }, [suggestionsResp]);

  const { currentTotalCents, normalizedTotalCents, changeableCount } = useMemo(() => {
    const expenseCats = categories.filter(
      (c) => c.kind === 'expense' && c.name.toLowerCase() !== 'uncategorized'
    );
    let cur = 0;
    let norm = 0;
    let changed = 0;
    for (const c of expenseCats) {
      const curB = c.monthly_budget_cents ?? 0;
      const sug = suggestionById.get(c.id)?.suggested_budget_cents ?? null;
      cur += curB;
      if (sug !== null) {
        norm += sug;
        if (sug !== c.monthly_budget_cents) changed += 1;
      } else {
        norm += curB;
      }
    }
    return { currentTotalCents: cur, normalizedTotalCents: norm, changeableCount: changed };
  }, [categories, suggestionById]);

  const windowLabel = useMemo(() => {
    if (!suggestionsResp || suggestionsResp.months_evaluated === 0) {
      return 'No prior spending history yet';
    }
    const { window_start_month: s, window_end_month: e, months_evaluated: n } = suggestionsResp;
    if (s && e) {
      return s === e
        ? `${formatShortMonth(s)} (1 mo)`
        : `${formatShortMonth(s)} – ${formatShortMonth(e)} (${n} completed mo)`;
    }
    return `${n} completed mo`;
  }, [suggestionsResp]);

  const handleCreateCategory = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitting(true);
    onError(null);
    try {
      await api.createCategory({
        name: catForm.name,
        kind: catForm.kind,
        color: catForm.color,
        monthly_budget_cents: catForm.budget_cents,
      });
      setCatForm({ name: '', kind: 'expense', color: '#6366f1', budget_cents: null });
      onNotice('Category created.');
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed creating category');
    } finally {
      setSubmitting(false);
    }
  };

  const handleSaveBudget = async (catId: string, cents: number | null) => {
    onError(null);
    try {
      await api.updateCategory(catId, { monthly_budget_cents: cents });
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed updating budget');
    }
  };

  const handleNormalizeOne = async (catId: string, name: string, targetCents: number) => {
    setNormalizingId(catId);
    onError(null);
    try {
      await api.normalizeBudgets({
        category_ids: [catId],
        months: lookbackMonths,
        method,
        round_to_cents: roundToCents,
        buffer_pct: bufferPct,
      });
      onNotice(`Normalized "${name}" monthly budget to ${formatMoney(targetCents)}/mo.`);
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed normalizing budget');
    } finally {
      setNormalizingId(null);
    }
  };

  const handleNormalizeAll = async () => {
    setNormalizingAll(true);
    onError(null);
    try {
      const res = await api.normalizeBudgets({
        months: lookbackMonths,
        method,
        round_to_cents: roundToCents,
        buffer_pct: bufferPct,
      });
      onNotice(
        `Normalized ${res.updated_count} expense ${res.updated_count === 1 ? 'category' : 'categories'} based on ${res.months_evaluated} prior ${res.months_evaluated === 1 ? 'month' : 'months'} (${method}).`
      );
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed normalizing budgets');
    } finally {
      setNormalizingAll(false);
    }
  };

  const handleDeleteCategory = async (catId: string) => {
    onError(null);
    try {
      await api.deleteCategory(catId);
      onNotice('Category deleted.');
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed deleting category');
    }
  };

  return (
    <div className="space-y-6">
      {/* Normalize Budgets From Prior Months Panel */}
      <div className="rounded-2xl border border-indigo-500/25 bg-indigo-500/5 p-4 dark:bg-slate-900/80">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <Sparkles className="h-4 w-4 text-indigo-500 dark:text-indigo-400" />
              <h2 className="text-sm font-bold">Normalize Budgets from Previous Months</h2>
              <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 text-[10px] font-semibold text-indigo-600 dark:text-indigo-300">
                {loadingSuggestions ? 'Calculating…' : windowLabel}
              </span>
            </div>
            <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
              Calculate realistic monthly limits from prior completed months (excluding the
              in-progress month). Apply individually on any category below or normalize all at once.
            </p>
          </div>
          <button
            type="button"
            disabled={normalizingAll || loadingSuggestions || changeableCount === 0}
            onClick={() => void handleNormalizeAll()}
            className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-40"
          >
            <Sparkles className="h-3.5 w-3.5" />
            {normalizingAll
              ? 'Normalizing…'
              : changeableCount > 0
                ? `Normalize All (${changeableCount})`
                : 'All Up to Date'}
          </button>
        </div>

        <div className="mt-3 flex flex-wrap items-center justify-between gap-3 border-t border-indigo-500/15 pt-3 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <label className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-2.5 py-1.5 dark:border-slate-800 dark:bg-slate-950">
              <span className="text-[11px] font-medium text-slate-500">Lookback:</span>
              <select
                value={lookbackMonths}
                onChange={(e) => setLookbackMonths(Number(e.target.value))}
                className="bg-transparent text-xs font-semibold focus:outline-none"
              >
                <option value={3}>Last 3 Months</option>
                <option value={6}>Last 6 Months</option>
                <option value={12}>Last 12 Months</option>
                <option value={0}>All Completed Months</option>
              </select>
            </label>

            <label className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-2.5 py-1.5 dark:border-slate-800 dark:bg-slate-950">
              <span className="text-[11px] font-medium text-slate-500">Method:</span>
              <select
                value={method}
                onChange={(e) => setMethod(e.target.value as BudgetNormalizeMethod)}
                className="bg-transparent text-xs font-semibold focus:outline-none"
              >
                <option value="average">Monthly Average</option>
                <option value="median">Monthly Median (smooths spikes)</option>
              </select>
            </label>

            <label className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-2.5 py-1.5 dark:border-slate-800 dark:bg-slate-950">
              <span className="text-[11px] font-medium text-slate-500">Round:</span>
              <select
                value={roundToCents}
                onChange={(e) => setRoundToCents(Number(e.target.value))}
                className="bg-transparent text-xs font-semibold focus:outline-none"
              >
                <option value={0}>Exact</option>
                <option value={500}>Nearest $5</option>
                <option value={1000}>Nearest $10</option>
                <option value={2500}>Nearest $25</option>
                <option value={5000}>Nearest $50</option>
              </select>
            </label>

            <label className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-2.5 py-1.5 dark:border-slate-800 dark:bg-slate-950">
              <span className="text-[11px] font-medium text-slate-500">Buffer:</span>
              <select
                value={bufferPct}
                onChange={(e) => setBufferPct(Number(e.target.value))}
                className="bg-transparent text-xs font-semibold focus:outline-none"
              >
                <option value={0}>0% (exact)</option>
                <option value={5}>+5% cushion</option>
                <option value={10}>+10% cushion</option>
                <option value={-5}>-5% stretch goal</option>
                <option value={-10}>-10% stretch goal</option>
              </select>
            </label>
          </div>

          <div className="font-mono-num text-[11px] text-slate-500">
            Total Monthly Budget:{' '}
            <span className="font-semibold text-slate-700 dark:text-slate-300">
              {formatMoney(currentTotalCents)}
            </span>
            {' → '}
            <strong className="text-indigo-600 dark:text-indigo-300">
              {formatMoney(normalizedTotalCents)}/mo
            </strong>
          </div>
        </div>
      </div>

      {/* Add Category Form */}
      <form
        onSubmit={handleCreateCategory}
        className="grid gap-3 rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80 sm:grid-cols-5"
      >
        <input
          type="text"
          required
          placeholder="New category name"
          value={catForm.name}
          onChange={(e) => setCatForm({ ...catForm, name: e.target.value })}
          className="rounded-xl border border-slate-300 bg-transparent px-3 py-2 text-xs dark:border-slate-700"
        />
        <select
          value={catForm.kind}
          onChange={(e) => setCatForm({ ...catForm, kind: e.target.value })}
          className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="expense">Expense</option>
          <option value="income">Income</option>
          <option value="savings">Savings</option>
          <option value="transfer">Transfer</option>
        </select>
        <input
          type="color"
          value={catForm.color}
          onChange={(e) => setCatForm({ ...catForm, color: e.target.value })}
          className="h-9 w-full rounded-xl border border-slate-700 bg-transparent p-1"
        />
        <NullableMoneyInput
          valueCents={catForm.budget_cents}
          onChangeCents={(cents) => setCatForm({ ...catForm, budget_cents: cents })}
          placeholder="Monthly budget ($)"
          aria-label="New category monthly budget"
          className="rounded-xl border border-slate-300 bg-transparent px-3 py-2 font-mono-num text-xs dark:border-slate-700"
        />
        <button
          type="submit"
          disabled={submitting}
          className="rounded-xl bg-indigo-600 px-3 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
        >
          {submitting ? 'Adding...' : 'Add Category'}
        </button>
      </form>

      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {categories.map((c) => (
          <CategoryBudgetCard
            key={c.id}
            category={c}
            suggestion={suggestionById.get(c.id)}
            method={method}
            busy={normalizingAll || normalizingId === c.id}
            onSaveBudget={handleSaveBudget}
            onNormalizeOne={handleNormalizeOne}
            onDelete={handleDeleteCategory}
          />
        ))}
      </div>
    </div>
  );
}
