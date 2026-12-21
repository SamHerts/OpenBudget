import { useState } from 'react';
import { AlertTriangle, ChevronRight, Pencil, PiggyBank } from 'lucide-react';
import { api } from '../../lib/api';
import { formatMoney, formatPct } from '../../lib/format';
import type { MonthlyDashboardOverview } from '../../lib/types';
import { MoneyInput } from '../MoneyInput';

interface SavedInvestedCardProps {
  overview: MonthlyDashboardOverview;
  isSingleMonth: boolean;
  /** Called after the target changes, to reload the overview. */
  onTargetChanged: () => void;
  onOpenTaxes: () => void;
}

/**
 * Saved/Invested for the selected period: money put into investment accounts, savings
 * categories and mortgage principal, less withdrawals; with an optional monthly target
 * and flags for retirement/HSA withdrawals that may be taxable.
 */
export function SavedInvestedCard({
  overview,
  isSingleMonth,
  onTargetChanged,
  onOpenTaxes,
}: SavedInvestedCardProps) {
  const s = overview.saved_invested;
  const [editing, setEditing] = useState(false);
  const [draftCents, setDraftCents] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const parts = [
    {
      label: 'Contributions to investment accounts',
      cents: s.contributions_cents,
      hint: 'Transfers linked as contributions (checking → brokerage, IRA, HSA)',
    },
    {
      label: '401(k) from paychecks',
      cents: s.payroll_retirement_cents,
      hint: 'Employee 401(k) deductions on your paystubs, by pay date',
    },
    {
      label: 'Employer match',
      cents: s.employer_match_cents,
      hint: 'Employer contributions on your retirement statements, spread evenly over each statement period',
    },
    {
      label: 'Savings categories',
      cents: s.savings_category_cents,
      hint: 'Transactions in a savings-kind category that are not linked transfers yet',
    },
    {
      label: 'Mortgage principal',
      cents: s.mortgage_principal_cents,
      hint: 'Principal part of mortgage payments matched to their statements',
    },
    {
      label: 'Withdrawals',
      cents: -s.withdrawals_cents,
      hint: 'Transfers linked as withdrawals back into cash accounts',
    },
  ].filter((p) => p.cents !== 0);

  const target = s.target_cents;
  const progressPct = target && target > 0 ? Math.max(0, (s.total_cents / target) * 100) : null;

  const startEdit = () => {
    setDraftCents(s.monthly_target_cents ?? 0);
    setError(null);
    setEditing(true);
  };

  const saveTarget = async (cents: number | null) => {
    setSaving(true);
    setError(null);
    try {
      await api.setSavingsTarget(cents && cents > 0 ? cents : null);
      setEditing(false);
      onTargetChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed saving the target');
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      data-ai-target="dashboard-saved-invested"
      className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
    >
      <div className="grid gap-5 md:grid-cols-3">
        {/* Total */}
        <div>
          <div className="flex items-center gap-2">
            <span className="rounded-lg bg-emerald-500/10 p-1.5 text-emerald-600 dark:text-emerald-400">
              <PiggyBank className="h-4 w-4" />
            </span>
            <h2 className="text-base font-semibold">Saved & Invested</h2>
          </div>
          <p
            className={`mt-2 font-mono-num text-2xl font-semibold ${
              s.total_cents < 0 ? 'text-rose-600 dark:text-rose-400' : ''
            }`}
          >
            {formatMoney(s.total_cents, { showSign: s.total_cents < 0 })}
          </p>
          <p className="mt-1 text-xs text-slate-500">
            {s.rate_base_cents > 0
              ? `${formatPct(s.rate_pct)} of income${
                  s.payroll_retirement_cents + s.employer_match_cents !== 0 ? ' incl. 401(k) pay' : ''
                }`
              : 'No income recorded'}
            {!isSingleMonth && ` • Avg ${formatMoney(s.avg_monthly_cents)}/mo`}
          </p>
          <p className="mt-2 text-[11px] leading-snug text-slate-500">
            Not counted as spending.
            {s.payroll_retirement_cents + s.employer_match_cents !== 0 &&
              ` 401(k) money goes straight from pay to the plan, so the rate divides by income plus ${formatMoney(
                s.payroll_retirement_cents + s.employer_match_cents,
              )} of it.`}
          </p>
        </div>

        {/* Breakdown */}
        <div>
          <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">Breakdown</h3>
          {parts.length === 0 ? (
            <p className="mt-2 text-xs text-slate-500">
              Nothing saved or invested in {overview.date_range_label}.
            </p>
          ) : (
            <ul className="mt-2 space-y-1.5">
              {parts.map((p) => (
                <li key={p.label} className="flex items-center justify-between gap-3 text-xs" title={p.hint}>
                  <span className="text-slate-600 dark:text-slate-300">{p.label}</span>
                  <span
                    className={`font-mono-num font-medium ${
                      p.cents < 0 ? 'text-rose-600 dark:text-rose-400' : ''
                    }`}
                  >
                    {formatMoney(p.cents, { showSign: p.cents < 0 })}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>

        {/* Target */}
        <div>
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500">Target</h3>
            {!editing && (
              <button
                type="button"
                onClick={startEdit}
                className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-indigo-500 hover:bg-indigo-500/10"
              >
                <Pencil className="h-3 w-3" />
                {s.monthly_target_cents ? 'Edit' : 'Set a monthly target'}
              </button>
            )}
          </div>
          {editing ? (
            <form
              className="mt-2 space-y-2"
              onSubmit={(e) => {
                e.preventDefault();
                void saveTarget(draftCents);
              }}
            >
              <label className="block text-[11px] text-slate-500">
                Save per month
                <MoneyInput
                  valueCents={draftCents}
                  onChangeCents={setDraftCents}
                  aria-label="Monthly savings target"
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-900"
                />
              </label>
              <div className="flex gap-2">
                <button
                  type="submit"
                  disabled={saving}
                  className="rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-60"
                >
                  Save
                </button>
                {s.monthly_target_cents !== null && (
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => void saveTarget(null)}
                    className="rounded-lg px-3 py-1.5 text-xs font-medium text-rose-600 hover:bg-rose-500/10 disabled:opacity-60"
                  >
                    Remove
                  </button>
                )}
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => setEditing(false)}
                  className="rounded-lg px-3 py-1.5 text-xs font-medium text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
                >
                  Cancel
                </button>
              </div>
              {error && <p className="text-xs text-rose-600">{error}</p>}
            </form>
          ) : target !== null && progressPct !== null ? (
            <div className="mt-2">
              <div className="flex items-baseline justify-between text-xs">
                <span className="text-slate-600 dark:text-slate-300">
                  {formatMoney(s.total_cents)} of {formatMoney(target)}
                </span>
                <span className="font-mono-num font-medium">{formatPct(progressPct)}</span>
              </div>
              <div
                className="mt-1.5 h-2 overflow-hidden rounded-full bg-slate-200 dark:bg-slate-800"
                role="progressbar"
                aria-valuenow={Math.round(progressPct)}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-label="Progress toward savings target"
              >
                <div
                  className={`h-full rounded-full ${progressPct >= 100 ? 'bg-emerald-500' : 'bg-indigo-500'}`}
                  style={{ width: `${Math.min(100, progressPct)}%` }}
                />
              </div>
              <p className="mt-1.5 text-[11px] text-slate-500">
                {formatMoney(s.monthly_target_cents ?? 0)}/mo
                {!isSingleMonth && ` • scaled to ${overview.timeframe_label}`}
              </p>
            </div>
          ) : (
            <p className="mt-2 text-xs text-slate-500">
              No target set. A monthly target shows how this period compares.
            </p>
          )}
        </div>
      </div>

      {s.retirement_withdrawals.length > 0 && (
        <div className="mt-4 space-y-2 border-t border-slate-200 pt-4 dark:border-slate-800">
          {s.retirement_withdrawals.map((w) => (
            <div
              key={w.transfer_id}
              className="flex items-start gap-2 rounded-xl border border-amber-300/60 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-500/30 dark:bg-amber-500/10 dark:text-amber-200"
            >
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <div className="min-w-0 flex-1">
                <p className="font-medium">
                  {formatMoney(w.amount_cents)} withdrawn from {w.from_account_name} to{' '}
                  {w.to_account_name} on {w.transfer_date}. Expect a {w.tax_form}.
                </p>
                <p className="mt-0.5 opacity-80">{w.note}</p>
              </div>
              <button
                type="button"
                onClick={onOpenTaxes}
                className="inline-flex shrink-0 items-center gap-0.5 rounded-lg px-1.5 py-0.5 font-medium hover:bg-amber-500/15"
              >
                Taxes
                <ChevronRight className="h-3 w-3" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
