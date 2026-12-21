import { useCallback, useEffect, useMemo, useState } from 'react';
import { Sparkles } from 'lucide-react';
import { api } from '../../lib/api';
import { formatMoney, formatShortMonth } from '../../lib/format';
import type { BudgetNormalizeMethod, BudgetSuggestionsResponse } from '../../lib/types';
import { Modal } from '../Modal';

interface SuggestBudgetsModalProps {
  open: boolean;
  onClose: () => void;
  onApplied: (message: string) => Promise<void>;
}

const selectClass =
  'rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs font-semibold dark:border-slate-700 dark:bg-slate-950';

/** Proposes monthly budgets from completed months' spending; applies the ones picked. */
export function SuggestBudgetsModal({ open, onClose, onApplied }: SuggestBudgetsModalProps) {
  const [months, setMonths] = useState(6);
  const [method, setMethod] = useState<BudgetNormalizeMethod>('average');
  const [roundTo, setRoundTo] = useState(500);
  const [bufferPct, setBufferPct] = useState(0);
  const [resp, setResp] = useState<BudgetSuggestionsResponse | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const r = await api.getBudgetSuggestions({
        months,
        method,
        round_to_cents: roundTo,
        buffer_pct: bufferPct,
      });
      setResp(r);
      // Pre-select every category whose suggestion differs from its current budget.
      setSelected(
        new Set(
          r.suggestions
            .filter(
              (s) =>
                s.category_name !== 'Uncategorized' &&
                s.suggested_budget_cents !== null &&
                s.suggested_budget_cents !== s.current_budget_cents
            )
            .map((s) => s.category_id)
        )
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed calculating suggestions');
    } finally {
      setLoading(false);
    }
  }, [months, method, roundTo, bufferPct]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const rows = useMemo(
    () =>
      (resp?.suggestions ?? []).filter(
        (s) => s.category_name !== 'Uncategorized' && s.suggested_budget_cents !== null
      ),
    [resp]
  );

  const totals = useMemo(() => {
    let current = 0;
    let next = 0;
    for (const s of rows) {
      current += s.current_budget_cents ?? 0;
      next += selected.has(s.category_id)
        ? (s.suggested_budget_cents ?? 0)
        : (s.current_budget_cents ?? 0);
    }
    return { current, next };
  }, [rows, selected]);

  const toggle = (id: string) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const apply = async () => {
    if (selected.size === 0) return;
    setApplying(true);
    setError(null);
    try {
      const res = await api.normalizeBudgets({
        category_ids: [...selected],
        months,
        method,
        round_to_cents: roundTo,
        buffer_pct: bufferPct,
      });
      await onApplied(
        `Updated ${res.updated_count} budget${res.updated_count === 1 ? '' : 's'} from ${res.months_evaluated} month${res.months_evaluated === 1 ? '' : 's'} of history.`
      );
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed applying budgets');
    } finally {
      setApplying(false);
    }
  };

  const windowLabel =
    resp && resp.window_start_month && resp.window_end_month
      ? `${formatShortMonth(resp.window_start_month)} – ${formatShortMonth(resp.window_end_month)} (${resp.months_evaluated} mo)`
      : 'No completed months yet';

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Suggest budgets from history"
      subtitle={`Based on completed months, excluding the current one • ${loading ? 'Calculating…' : windowLabel}`}
      maxWidth="max-w-3xl"
    >
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-3 text-[11px] text-slate-500">
          <label className="flex items-center gap-1.5">
            Lookback
            <select value={months} onChange={(e) => setMonths(Number(e.target.value))} className={selectClass}>
              <option value={3}>3 months</option>
              <option value={6}>6 months</option>
              <option value={12}>12 months</option>
              <option value={0}>All history</option>
            </select>
          </label>
          <label className="flex items-center gap-1.5">
            Method
            <select
              value={method}
              onChange={(e) => setMethod(e.target.value as BudgetNormalizeMethod)}
              className={selectClass}
            >
              <option value="average">Average</option>
              <option value="median">Median (ignores spikes)</option>
            </select>
          </label>
          <label className="flex items-center gap-1.5">
            Round
            <select value={roundTo} onChange={(e) => setRoundTo(Number(e.target.value))} className={selectClass}>
              <option value={0}>Exact</option>
              <option value={500}>$5</option>
              <option value={1000}>$10</option>
              <option value={2500}>$25</option>
              <option value={5000}>$50</option>
            </select>
          </label>
          <label className="flex items-center gap-1.5">
            Adjust
            <select value={bufferPct} onChange={(e) => setBufferPct(Number(e.target.value))} className={selectClass}>
              <option value={10}>+10% cushion</option>
              <option value={5}>+5% cushion</option>
              <option value={0}>None</option>
              <option value={-5}>−5% stretch</option>
              <option value={-10}>−10% stretch</option>
            </select>
          </label>
        </div>

        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
            {error}
          </div>
        )}

        <div className="max-h-[50vh] overflow-y-auto rounded-xl border border-slate-200 dark:border-slate-800">
          <table className="w-full text-xs">
            <thead className="sticky top-0 bg-slate-50 text-[10px] uppercase tracking-wide text-slate-500 dark:bg-slate-900">
              <tr>
                <th className="w-8 px-3 py-2" />
                <th className="px-2 py-2 text-left">Category</th>
                <th className="px-2 py-2 text-right">Avg</th>
                <th className="px-2 py-2 text-right">Median</th>
                <th className="px-2 py-2 text-right">Current</th>
                <th className="px-3 py-2 text-right">Suggested</th>
              </tr>
            </thead>
            <tbody>
              {rows.length === 0 && !loading && (
                <tr>
                  <td colSpan={6} className="px-3 py-6 text-center text-slate-500">
                    No spending history to suggest from.
                  </td>
                </tr>
              )}
              {rows.map((s) => {
                const same = s.suggested_budget_cents === s.current_budget_cents;
                const delta =
                  s.current_budget_cents !== null && s.suggested_budget_cents !== null
                    ? s.suggested_budget_cents - s.current_budget_cents
                    : null;
                return (
                  <tr
                    key={s.category_id}
                    onClick={() => !same && toggle(s.category_id)}
                    className={`border-t border-slate-100 dark:border-slate-800/70 ${same ? 'text-slate-400' : 'cursor-pointer hover:bg-slate-50 dark:hover:bg-slate-800/40'}`}
                  >
                    <td className="px-3 py-1.5">
                      <input
                        type="checkbox"
                        disabled={same}
                        checked={selected.has(s.category_id)}
                        onChange={() => toggle(s.category_id)}
                        onClick={(e) => e.stopPropagation()}
                        aria-label={`Apply suggestion for ${s.category_name}`}
                        className="h-3.5 w-3.5 accent-indigo-600"
                      />
                    </td>
                    <td className="px-2 py-1.5 font-medium">{s.category_name}</td>
                    <td className={`px-2 py-1.5 text-right font-mono-num ${method === 'average' ? 'font-semibold' : 'text-slate-500'}`}>
                      {formatMoney(s.avg_monthly_cents)}
                    </td>
                    <td className={`px-2 py-1.5 text-right font-mono-num ${method === 'median' ? 'font-semibold' : 'text-slate-500'}`}>
                      {formatMoney(s.median_monthly_cents)}
                    </td>
                    <td className="px-2 py-1.5 text-right font-mono-num text-slate-500">
                      {s.current_budget_cents !== null ? formatMoney(s.current_budget_cents) : '—'}
                    </td>
                    <td className="px-3 py-1.5 text-right font-mono-num">
                      <strong>{formatMoney(s.suggested_budget_cents ?? 0)}</strong>
                      {delta !== null && delta !== 0 && (
                        <span className="ml-1 text-[10px] text-slate-500">
                          ({delta > 0 ? '+' : '−'}
                          {formatMoney(Math.abs(delta))})
                        </span>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="font-mono-num text-[11px] text-slate-500">
            Total monthly budget {formatMoney(totals.current)} →{' '}
            <strong className="text-slate-800 dark:text-slate-200">{formatMoney(totals.next)}</strong>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl px-3 py-2 text-xs font-semibold text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={applying || loading || selected.size === 0}
              onClick={() => void apply()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-40"
            >
              <Sparkles className="h-3.5 w-3.5" />
              {applying ? 'Applying…' : `Apply ${selected.size} budget${selected.size === 1 ? '' : 's'}`}
            </button>
          </div>
        </div>
      </div>
    </Modal>
  );
}
