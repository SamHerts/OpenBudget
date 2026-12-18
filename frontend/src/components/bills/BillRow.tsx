import {
  AlertTriangle,
  ArrowLeftRight,
  BadgePercent,
  CalendarCheck2,
  CalendarClock,
  CheckCircle2,
  Clock,
  Pencil,
  RotateCcw,
  Trash2,
} from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type { BillStatusItem, TransactionsFilterIntent } from '../../lib/types';
import {
  describeBillSchedule,
  formatIsoDate,
  frequencyMeta,
  normalizeFrequency,
  ordinal,
} from './types';

interface BillRowProps {
  item: BillStatusItem;
  busy: boolean;
  showCadenceBadge?: boolean;
  onMarkPaid: (item: BillStatusItem) => void;
  onUnmarkPaid: (item: BillStatusItem) => void;
  onSyncDueDay: (item: BillStatusItem, typicalDay: number) => void;
  onEdit: (item: BillStatusItem) => void;
  onDelete: (id: string) => void;
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
}

export function BillRow({
  item,
  busy,
  showCadenceBadge = true,
  onMarkPaid,
  onUnmarkPaid,
  onSyncDueDay,
  onEdit,
  onDelete,
  onOpenTransactions,
}: BillRowProps) {
  const freq = normalizeFrequency(item.bill.frequency);
  const meta = frequencyMeta(freq);
  const hasOffset = item.offset_amount_cents > 0;
  const creditLabel = item.bill.offset_label || item.bill.offset_pattern || 'Card Credit';
  const scheduleLabel = describeBillSchedule(
    freq,
    item.bill.due_day,
    item.bill.anchor_date ?? item.effective_anchor_date
  );
  const isOffCycle = !item.is_due_in_period;
  const currentYear = new Date().getFullYear();
  const dueYear = Number.parseInt(item.due_date.slice(0, 4), 10);
  const dueFormatted = formatIsoDate(item.due_date, {
    includeYear: isOffCycle || dueYear !== currentYear,
  });

  const statusBadge = (() => {
    switch (item.status) {
      case 'paid':
        return {
          label: 'Paid',
          cls: 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400',
          icon: <CheckCircle2 className="h-3 w-3" />,
        };
      case 'overdue':
        return {
          label: 'Overdue',
          cls: 'bg-rose-500/15 text-rose-600 dark:text-rose-400',
          icon: <AlertTriangle className="h-3 w-3" />,
        };
      case 'awaiting':
        return {
          label: 'Awaiting stmt',
          cls: 'bg-amber-500/15 text-amber-600 dark:text-amber-400',
          icon: <Clock className="h-3 w-3" />,
        };
      case 'not_due':
        return item.cycle_paid
          ? {
              label: 'Paid for cycle',
              cls: 'bg-emerald-500/10 text-emerald-600 ring-1 ring-emerald-500/20 dark:text-emerald-400',
              icon: <CalendarCheck2 className="h-3 w-3" />,
            }
          : {
              label: 'Off-cycle',
              cls: 'bg-slate-500/15 text-slate-500 dark:text-slate-400',
              icon: <CalendarClock className="h-3 w-3" />,
            };
      default:
        return {
          label: 'Upcoming',
          cls: 'bg-sky-500/15 text-sky-600 dark:text-sky-400',
          icon: <CalendarClock className="h-3 w-3" />,
        };
    }
  })();

  return (
    <tr
      data-ai-target={`bill-${item.bill.id}`}
      className={`transition hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
        isOffCycle ? 'bg-slate-50/40 dark:bg-slate-950/20' : ''
      }`}
    >
      {/* Bill & Schedule */}
      <td className="px-4 py-3">
        <div className="flex flex-wrap items-center gap-1.5 font-semibold">
          <span className={isOffCycle ? 'text-slate-600 dark:text-slate-300' : ''}>
            {item.bill.name}
          </span>
          {showCadenceBadge && (
            <span
              className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${meta.badgeClass}`}
            >
              {meta.label}
            </span>
          )}
          {item.bill.autopay === 1 && (
            <span className="rounded bg-slate-500/15 px-1.5 py-0.5 text-[10px] font-medium text-slate-500 dark:text-slate-400">
              Autopay
            </span>
          )}
          {item.occurrences_in_period > 1 && (
            <span className="rounded bg-cyan-500/15 px-1.5 py-0.5 font-mono-num text-[10px] font-semibold text-cyan-600 dark:text-cyan-400">
              {item.occurrences_in_period}× this mo
            </span>
          )}
          {hasOffset && (
            <span
              title={creditLabel}
              className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                item.offset_matched || !item.bill.offset_pattern
                  ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                  : 'bg-sky-500/15 text-sky-600 dark:text-sky-400'
              }`}
            >
              <BadgePercent className="h-3 w-3" />
              {item.offset_matched
                ? `Credited -${formatMoney(item.offset_amount_cents)}`
                : item.bill.offset_pattern
                  ? `Est. credit -${formatMoney(item.offset_amount_cents)}`
                  : `Offset -${formatMoney(item.offset_amount_cents)}`}
            </span>
          )}
          {item.is_anomaly && (
            <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-500 dark:text-amber-400">
              <AlertTriangle className="h-3 w-3" />+{item.drift_pct?.toFixed(0)}% vs avg
            </span>
          )}
        </div>
        <div className="mt-0.5 flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[11px] text-slate-500">
          <span>{item.category_name ?? 'Uncategorized'}</span>
          {item.account_name && (
            <>
              <span>•</span>
              <span>{item.account_name}</span>
            </>
          )}
          <span>•</span>
          <span>{scheduleLabel}</span>
          {item.bill.vendor_pattern && (
            <>
              <span>•</span>
              {item.bill.vendor_match_type && item.bill.vendor_match_type !== 'contains' && (
                <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 font-mono text-[9px] font-semibold uppercase text-indigo-500 dark:text-indigo-400">
                  {item.bill.vendor_match_type}
                </span>
              )}
              <span className="font-mono text-[10px] text-slate-400">
                {item.bill.vendor_match_type === 'regex'
                  ? `/${item.bill.vendor_pattern}/`
                  : `“${item.bill.vendor_pattern}”`}
              </span>
            </>
          )}
        </div>
      </td>

      {/* Due / Next Due */}
      <td className="px-4 py-3 align-top">
        <div className="font-mono-num font-medium">
          {isOffCycle ? (
            <span className="text-slate-500 dark:text-slate-400">{dueFormatted}</span>
          ) : (
            <span>{dueFormatted}</span>
          )}
        </div>
        <div className="mt-0.5 space-y-0.5 text-[11px] text-slate-500">
          {isOffCycle ? (
            <div>
              {item.last_paid_date
                ? `Last paid ${formatIsoDate(item.last_paid_date, { includeYear: true })}`
                : 'Next scheduled due'}
            </div>
          ) : item.due_dates.length > 1 ? (
            <div className="font-mono-num text-[10px]">
              {item.due_dates.map((d) => formatIsoDate(d)).join(', ')}
            </div>
          ) : item.paid_date ? (
            <div>Paid {formatIsoDate(item.paid_date)}</div>
          ) : item.last_paid_date ? (
            <div>Last paid {formatIsoDate(item.last_paid_date)}</div>
          ) : null}

          {item.due_day_mismatch && item.typical_day !== null && (
            <div className="inline-flex items-center gap-1.5 rounded-md bg-amber-500/10 px-1.5 py-0.5 text-[10px] text-amber-600 dark:text-amber-400">
              <span>Usually {ordinal(item.typical_day)}</span>
              <button
                type="button"
                disabled={busy}
                onClick={() => onSyncDueDay(item, item.typical_day!)}
                title={`Update due day from ${ordinal(item.bill.due_day)} to ${ordinal(item.typical_day)}`}
                className="font-semibold underline hover:text-amber-500 disabled:opacity-50"
              >
                Sync
              </button>
            </div>
          )}
        </div>
      </td>

      {/* Status */}
      <td className="px-4 py-3 align-top">
        <span
          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${statusBadge.cls}`}
        >
          {statusBadge.icon}
          {statusBadge.label}
        </span>
        {item.status_detail && (
          <div className="mt-1 max-w-56 text-[10px] leading-snug text-slate-500">
            {item.status_detail}
          </div>
        )}
      </td>

      {/* 6M Avg */}
      <td className="px-4 py-3 text-right align-top font-mono-num text-slate-500">
        {item.avg_6m_cents !== null ? formatMoney(item.avg_6m_cents) : '—'}
      </td>

      {/* Net Amount */}
      <td className="px-4 py-3 text-right align-top font-mono-num">
        {isOffCycle ? (
          <>
            <div className="font-semibold text-slate-500 dark:text-slate-400">
              {formatMoney(item.net_amount_cents)}
              <span className="ml-0.5 text-[10px] font-normal">{meta.shortUnit}</span>
            </div>
            <div className="text-[10px] text-slate-400">
              {formatMoney(item.monthly_equivalent_cents)}/mo eq.
            </div>
          </>
        ) : (
          <>
            <div
              className={`font-bold ${
                hasOffset && item.net_amount_cents === 0
                  ? 'text-emerald-500 dark:text-emerald-400'
                  : ''
              }`}
            >
              {formatMoney(item.net_amount_cents)}
            </div>
            {hasOffset && (
              <div className="text-[10px] text-slate-500 line-through">
                {formatMoney(item.actual_amount_cents)}
              </div>
            )}
            {freq !== 'monthly' && (
              <div className="text-[10px] text-slate-500">
                ≈ {formatMoney(item.monthly_equivalent_cents)}/mo
              </div>
            )}
          </>
        )}
      </td>

      {/* Actions */}
      <td className="px-4 py-3 text-right align-top">
        <div className="inline-flex items-center gap-1">
          {item.is_due_in_period && item.status !== 'paid' && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onMarkPaid(item)}
              className="rounded-lg bg-emerald-500/15 px-2.5 py-1 text-[11px] font-semibold text-emerald-600 hover:bg-emerald-500/25 disabled:opacity-50 dark:text-emerald-400"
            >
              Mark Paid
            </button>
          )}
          {item.status === 'paid' && item.manual_payment_id && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onUnmarkPaid(item)}
              title="Undo manual Mark Paid"
              className="inline-flex items-center gap-1 rounded-lg border border-slate-300 px-2 py-1 text-[10px] font-medium text-slate-500 hover:border-amber-500/40 hover:text-amber-500 disabled:opacity-50 dark:border-slate-700 dark:text-slate-400"
            >
              <RotateCcw className="h-3 w-3" />
              Undo
            </button>
          )}
          {onOpenTransactions && (
            <button
              type="button"
              onClick={() =>
                onOpenTransactions({
                  search: item.bill.vendor_pattern.trim() || item.bill.name,
                  searchRegex: item.bill.vendor_match_type === 'regex',
                  accountId: item.bill.account_id ?? undefined,
                  includeTransfers: false,
                  contextTitle: `Bill History: ${item.bill.name}`,
                  contextSubtitle: item.bill.vendor_pattern
                    ? item.bill.vendor_match_type === 'regex'
                      ? `Regex /${item.bill.vendor_pattern}/`
                      : `Matching "${item.bill.vendor_pattern}"`
                    : undefined,
                  returnTo: 'bills',
                  returnLabel: 'Back to Bills',
                })
              }
              title={`View transactions matching ${item.bill.name}`}
              className="rounded-lg p-1 text-slate-400 hover:text-indigo-500 dark:hover:text-indigo-400"
            >
              <ArrowLeftRight className="h-3.5 w-3.5" />
            </button>
          )}
          <button
            type="button"
            onClick={() => onEdit(item)}
            title="Edit bill & schedule"
            className="rounded-lg p-1 text-slate-400 hover:text-indigo-500 dark:hover:text-indigo-400"
          >
            <Pencil className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => onDelete(item.bill.id)}
            title="Delete bill"
            className="rounded-lg p-1 text-slate-400 hover:text-rose-500 disabled:opacity-50 dark:hover:text-rose-400"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </td>
    </tr>
  );
}
