import type { BudgetCategoryMonth, BudgetMonthResponse } from '../../lib/types';

export type BudgetStatus = 'over' | 'ahead' | 'on_track' | 'unbudgeted' | 'upcoming';

/** Spending more than this share above the straight-line pace counts as "ahead of pace". */
const PACE_TOLERANCE = 1.1;
/** At or below this many charges a month, spending is treated as a one-off bill (rent,
 *  insurance) that lands all at once, so pacing it against the calendar is meaningless. */
const LUMP_SUM_MAX_CHARGES = 2;

/** Whether an even daily pace is a meaningful yardstick for this category's spending. */
export function isPaced(cat: Pick<BudgetCategoryMonth, 'transaction_count'>) {
  return cat.transaction_count > LUMP_SUM_MAX_CHARGES;
}

/** Share of the month that has passed, 0–1. */
export function monthProgress(month: Pick<BudgetMonthResponse, 'days_elapsed' | 'days_in_month'>) {
  return month.days_in_month > 0 ? month.days_elapsed / month.days_in_month : 0;
}

/** Straight-line amount expected to be spent by today. */
export function expectedByNow(available: number, progress: number) {
  return Math.round(Math.max(available, 0) * progress);
}

export function categoryStatus(
  cat: Pick<BudgetCategoryMonth, 'available_cents' | 'spent_cents'> &
    Partial<Pick<BudgetCategoryMonth, 'transaction_count'>>,
  month: Pick<BudgetMonthResponse, 'days_elapsed' | 'days_in_month' | 'is_current_month' | 'is_future_month'>
): BudgetStatus {
  if (cat.available_cents === null) return 'unbudgeted';
  if (month.is_future_month) return 'upcoming';
  if (cat.spent_cents > cat.available_cents) return 'over';
  // Totals (no transaction_count) are always paced.
  const paced = cat.transaction_count === undefined || isPaced({ transaction_count: cat.transaction_count });
  if (month.is_current_month && paced) {
    const expected = expectedByNow(cat.available_cents, monthProgress(month));
    if (cat.spent_cents > expected * PACE_TOLERANCE && cat.spent_cents > 0) return 'ahead';
  }
  return 'on_track';
}

export const STATUS_STYLE: Record<
  BudgetStatus,
  { label: string; pill: string; bar: string }
> = {
  over: {
    label: 'Over budget',
    pill: 'bg-rose-500/10 text-rose-600 dark:text-rose-400',
    bar: 'bg-rose-500',
  },
  ahead: {
    label: 'Ahead of pace',
    pill: 'bg-amber-500/10 text-amber-600 dark:text-amber-400',
    bar: 'bg-amber-500',
  },
  on_track: {
    label: 'On track',
    pill: 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400',
    bar: 'bg-emerald-500',
  },
  unbudgeted: {
    label: 'No budget',
    pill: 'bg-slate-500/10 text-slate-500 dark:text-slate-400',
    bar: 'bg-slate-400',
  },
  upcoming: {
    label: 'Upcoming',
    pill: 'bg-slate-500/10 text-slate-500 dark:text-slate-400',
    bar: 'bg-slate-400',
  },
};
