import { type ComponentType, useEffect, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  CircleSlash,
  Clock,
  Repeat,
  TrendingUp,
} from 'lucide-react';
import { currentMonthKey, formatMoney, formatShortMonth } from '../../lib/format';
import type { BudgetCategoryMonth, BudgetMonthResponse, UpdateCategoryPayload } from '../../lib/types';
import { NullableMoneyInput } from '../MoneyInput';
import { SpendSparkline } from './SpendSparkline';
import {
  type BudgetStatus,
  STATUS_STYLE,
  categoryStatus,
  expectedByNow,
  isPaced,
  monthProgress,
} from './budgetStatus';

const STATUS_ICON: Record<BudgetStatus, ComponentType<{ className?: string }>> = {
  over: AlertTriangle,
  ahead: TrendingUp,
  on_track: CheckCircle2,
  unbudgeted: CircleSlash,
  upcoming: Clock,
};

export function StatusPill({ status }: { status: BudgetStatus }) {
  const Icon = STATUS_ICON[status];
  const s = STATUS_STYLE[status];
  return (
    <span
      className={`inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[10px] font-semibold ${s.pill}`}
    >
      <Icon className="h-3 w-3" />
      {s.label}
    </span>
  );
}

/** Progress bar of spent vs. available with a tick at today's straight-line pace. */
export function BudgetBar({
  spent,
  available,
  pace,
  status,
}: {
  spent: number;
  available: number;
  /** 0–1 share of the month elapsed, or null to hide the pace marker. */
  pace: number | null;
  status: BudgetStatus;
}) {
  const pct = available > 0 ? Math.min((spent / available) * 100, 100) : spent > 0 ? 100 : 0;
  return (
    <div className="relative h-2 w-full rounded-full bg-slate-100 dark:bg-slate-800">
      <div
        className={`h-full rounded-full transition-all ${STATUS_STYLE[status].bar}`}
        style={{ width: `${pct}%` }}
      />
      {pace !== null && pace > 0 && pace < 1 && (
        <div
          title="Where spending would be today at an even pace"
          className="absolute -top-0.5 h-3 w-0.5 rounded-full bg-slate-700 dark:bg-slate-200"
          style={{ left: `calc(${pace * 100}% - 1px)` }}
        />
      )}
    </div>
  );
}

function RolloverEditor({
  cat,
  saving,
  onSave,
}: {
  cat: BudgetCategoryMonth;
  saving: boolean;
  onSave: (patch: UpdateCategoryPayload) => Promise<void>;
}) {
  const [enabled, setEnabled] = useState(cat.rollover_enabled);
  const [start, setStart] = useState(cat.rollover_start_month ?? currentMonthKey());
  const [carryNegative, setCarryNegative] = useState(cat.rollover_carry_negative);
  const [cap, setCap] = useState<number | null>(cat.rollover_cap_cents);

  useEffect(() => {
    setEnabled(cat.rollover_enabled);
    setStart(cat.rollover_start_month ?? currentMonthKey());
    setCarryNegative(cat.rollover_carry_negative);
    setCap(cat.rollover_cap_cents);
  }, [cat]);

  const dirty =
    enabled !== cat.rollover_enabled ||
    (enabled &&
      (start !== (cat.rollover_start_month ?? currentMonthKey()) ||
        carryNegative !== cat.rollover_carry_negative ||
        cap !== cat.rollover_cap_cents));

  return (
    <div className="space-y-2.5">
      <label className="flex items-center gap-2 text-xs font-semibold">
        <input
          type="checkbox"
          checked={enabled}
          onChange={(e) => setEnabled(e.target.checked)}
          className="h-3.5 w-3.5 accent-indigo-600"
        />
        <Repeat className="h-3.5 w-3.5 text-indigo-500" />
        Roll unspent budget into next month
      </label>
      {enabled && (
        <div className="space-y-2 pl-5 text-[11px] text-slate-500">
          <label className="flex items-center gap-2">
            <span className="w-28">Start carrying from</span>
            <input
              type="month"
              value={start}
              onChange={(e) => setStart(e.target.value)}
              className="rounded-lg border border-slate-300 bg-transparent px-2 py-1 text-xs text-slate-900 dark:border-slate-700 dark:text-slate-100"
            />
          </label>
          <label className="flex items-center gap-2">
            <span className="w-28">Cap carry at</span>
            <NullableMoneyInput
              valueCents={cap}
              onChangeCents={setCap}
              placeholder="No cap"
              aria-label={`Rollover cap for ${cat.category_name}`}
              className="w-24 rounded-lg border border-slate-300 bg-transparent px-2 py-1 text-right font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:text-slate-100"
            />
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={carryNegative}
              onChange={(e) => setCarryNegative(e.target.checked)}
              className="h-3.5 w-3.5 accent-indigo-600"
            />
            Carry overspending forward too (reduces next month)
          </label>
          <p className="text-[10px] text-slate-400">
            Uses the current monthly budget for every month since the start month.
          </p>
        </div>
      )}
      <button
        type="button"
        disabled={!dirty || saving}
        onClick={() =>
          void onSave(
            enabled
              ? {
                  rollover_enabled: true,
                  rollover_start_month: start || null,
                  rollover_carry_negative: carryNegative,
                  rollover_cap_cents: cap,
                }
              : { rollover_enabled: false }
          )
        }
        className="rounded-lg bg-indigo-600 px-3 py-1 text-[11px] font-semibold text-white hover:bg-indigo-500 disabled:opacity-40"
      >
        {saving ? 'Saving…' : 'Save rollover'}
      </button>
    </div>
  );
}

interface BudgetCategoryRowProps {
  cat: BudgetCategoryMonth;
  month: BudgetMonthResponse;
  onUpdate: (id: string, patch: UpdateCategoryPayload) => Promise<void>;
  onOpenTransactions: (cat: BudgetCategoryMonth) => void;
}

export function BudgetCategoryRow({ cat, month, onUpdate, onOpenTransactions }: BudgetCategoryRowProps) {
  const [draft, setDraft] = useState<number | null>(cat.monthly_budget_cents);
  const [saving, setSaving] = useState(false);
  const [expanded, setExpanded] = useState(false);

  useEffect(() => {
    setDraft(cat.monthly_budget_cents);
  }, [cat.monthly_budget_cents]);

  const save = async (patch: UpdateCategoryPayload) => {
    setSaving(true);
    try {
      await onUpdate(cat.category_id, patch);
    } finally {
      setSaving(false);
    }
  };

  const commitBudget = () => {
    if (draft !== cat.monthly_budget_cents) void save({ monthly_budget_cents: draft });
  };

  const status = categoryStatus(cat, month);
  const progress = monthProgress(month);
  const available = cat.available_cents;
  const remaining = cat.remaining_cents;
  const typical = cat.avg_prior_cents;
  // Round the typical spend to the nearest $5 for a one-click budget.
  const typicalRounded = typical > 0 ? Math.max(500, Math.round(typical / 500) * 500) : null;

  let paceNote: string | null = null;
  if (available !== null && month.is_current_month && status !== 'over' && isPaced(cat)) {
    const expected = expectedByNow(available, progress);
    const diff = cat.spent_cents - expected;
    if (Math.abs(diff) >= 100) {
      paceNote = diff > 0 ? `${formatMoney(diff)} ahead of pace` : `${formatMoney(-diff)} under pace`;
    }
  }

  return (
    <div className="rounded-xl transition hover:bg-slate-50 dark:hover:bg-slate-800/40">
      <div className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-2 px-3 py-2.5 lg:grid-cols-[minmax(0,1.3fr)_132px_120px_minmax(0,1.6fr)_24px]">
        {/* Name + status */}
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="h-2.5 w-2.5 shrink-0 rounded-full" style={{ backgroundColor: cat.color }} />
            <span className="truncate text-sm font-medium">{cat.category_name}</span>
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-1.5 pl-[18px]">
            <StatusPill status={status} />
            {cat.rollover_enabled && (
              <span
                title={`Rollover on since ${cat.rollover_start_month ? formatShortMonth(cat.rollover_start_month) : 'this month'}`}
                className="inline-flex items-center gap-1 rounded-full bg-indigo-500/10 px-1.5 py-0.5 text-[10px] font-semibold text-indigo-600 dark:text-indigo-300"
              >
                <Repeat className="h-3 w-3" />
                {cat.rollover_in_cents === 0
                  ? 'Rollover'
                  : `${cat.rollover_in_cents > 0 ? '+' : ''}${formatMoney(cat.rollover_in_cents)} carried`}
              </span>
            )}
          </div>
        </div>

        {/* History */}
        <div className="hidden lg:block">
          <SpendSparkline
            months={month.history_months}
            values={cat.history_cents}
            budgetCents={cat.monthly_budget_cents}
            color={cat.color}
            activeMonth={month.month}
            categoryName={cat.category_name}
          />
        </div>

        {/* Budget input */}
        <div className="text-right lg:text-left">
          <div
            onBlur={commitBudget}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                commitBudget();
              }
            }}
          >
            <NullableMoneyInput
              valueCents={draft}
              onChangeCents={setDraft}
              disabled={saving}
              placeholder="Set budget"
              aria-label={`Monthly budget for ${cat.category_name}`}
              className="w-28 rounded-lg border border-slate-300 bg-transparent px-2 py-1 text-right font-mono-num text-xs dark:border-slate-700"
            />
          </div>
          <div className="mt-0.5 text-[10px] text-slate-400">
            {typical > 0 ? (
              <>
                typical {formatMoney(typical)}
                {typicalRounded !== null && typicalRounded !== cat.monthly_budget_cents && (
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => void save({ monthly_budget_cents: typicalRounded })}
                    title={`Set budget to ${formatMoney(typicalRounded)} (6-month average, nearest $5)`}
                    className="ml-1 font-semibold text-indigo-500 hover:underline"
                  >
                    use
                  </button>
                )}
              </>
            ) : (
              'no recent spend'
            )}
          </div>
        </div>

        {/* Progress */}
        <div className="col-span-2 lg:col-span-1">
          <div className="mb-1 flex items-baseline justify-between gap-2 text-xs">
            <button
              type="button"
              onClick={() => onOpenTransactions(cat)}
              title={`View ${cat.transaction_count} ${cat.category_name} transaction(s)`}
              className="font-mono-num hover:text-indigo-500 hover:underline"
            >
              <strong className={status === 'over' ? 'text-rose-500' : ''}>
                {formatMoney(cat.spent_cents)}
              </strong>
              {available !== null && (
                <span className="text-slate-500"> of {formatMoney(available)}</span>
              )}
            </button>
            {remaining !== null && (
              <span
                className={`font-mono-num text-[11px] ${remaining < 0 ? 'font-semibold text-rose-500' : 'text-slate-500'}`}
              >
                {remaining < 0 ? `${formatMoney(-remaining)} over` : `${formatMoney(remaining)} left`}
              </span>
            )}
          </div>
          {available !== null ? (
            <BudgetBar
              spent={cat.spent_cents}
              available={available}
              pace={month.is_current_month && isPaced(cat) ? progress : null}
              status={status}
            />
          ) : (
            <div className="h-2 w-full rounded-full border border-dashed border-slate-200 dark:border-slate-700" />
          )}
          {paceNote && <div className="mt-1 text-[10px] text-slate-400">{paceNote}</div>}
        </div>

        <button
          type="button"
          onClick={() => setExpanded((x) => !x)}
          aria-expanded={expanded}
          aria-label={`${expanded ? 'Hide' : 'Show'} options for ${cat.category_name}`}
          className="hidden rounded-lg p-1 text-slate-400 hover:bg-slate-200/60 hover:text-slate-600 lg:block dark:hover:bg-slate-700/60"
        >
          <ChevronDown className={`h-4 w-4 transition ${expanded ? 'rotate-180' : ''}`} />
        </button>
        <button
          type="button"
          onClick={() => setExpanded((x) => !x)}
          aria-expanded={expanded}
          className="col-span-2 text-left text-[11px] font-medium text-indigo-500 lg:hidden"
        >
          {expanded ? 'Hide options' : 'Rollover & history'}
        </button>
      </div>

      {expanded && (
        <div className="grid gap-4 border-t border-slate-200/70 px-3 py-3 sm:grid-cols-2 lg:pl-[30px] dark:border-slate-800">
          {cat.monthly_budget_cents === null ? (
            <p className="text-[11px] text-slate-500">Set a monthly budget to enable rollover.</p>
          ) : (
            <RolloverEditor cat={cat} saving={saving} onSave={save} />
          )}
          <div className="space-y-1.5 text-[11px] text-slate-500">
            <div className="lg:hidden">
              <SpendSparkline
                months={month.history_months}
                values={cat.history_cents}
                budgetCents={cat.monthly_budget_cents}
                color={cat.color}
                activeMonth={month.month}
                categoryName={cat.category_name}
              />
            </div>
            <div className="font-mono-num">
              12-mo range {formatMoney(Math.min(...cat.history_cents))} –{' '}
              {formatMoney(Math.max(...cat.history_cents))} • 6-mo avg {formatMoney(typical)}
            </div>
            {cat.rollover_in_cents !== 0 && cat.monthly_budget_cents !== null && (
              <div className="font-mono-num">
                {formatMoney(cat.monthly_budget_cents)} budget{' '}
                {cat.rollover_in_cents > 0 ? '+' : '−'} {formatMoney(Math.abs(cat.rollover_in_cents))}{' '}
                carried = {formatMoney(cat.available_cents ?? 0)} available
              </div>
            )}
            <button
              type="button"
              onClick={() => onOpenTransactions(cat)}
              className="font-semibold text-indigo-500 hover:underline"
            >
              View {cat.transaction_count} transaction{cat.transaction_count === 1 ? '' : 's'} →
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
