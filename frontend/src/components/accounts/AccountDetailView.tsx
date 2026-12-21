import { useEffect, useState } from 'react';
import { AlertTriangle, ArrowLeft, ArrowLeftRight } from 'lucide-react';
import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { api } from '../../lib/api';
import { accountTypeLabel, formatMoney } from '../../lib/format';
import type { AccountDetail, ReconciledPeriod } from '../../lib/types';
import { ChartMoneyTooltip } from '../charts/shared';
import { TRANSFER_KIND_LABELS } from '../transactions/TransferLinkModal';

interface AccountDetailViewProps {
  accountId: string;
  onBack: () => void;
  /** Opens the Transactions page filtered to this account. */
  onOpenTransactions?: () => void;
}

const SOURCE_LABELS: Record<string, string> = {
  document: 'Statement',
  manual: 'Manual entry',
  check_in: 'Check-in',
};

function shortDate(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    year: '2-digit',
  });
}

function Stat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="rounded-xl border border-slate-200 bg-white p-3.5 dark:border-slate-800 dark:bg-slate-900">
      <div className="text-[11px] font-semibold uppercase tracking-wide text-slate-500">
        {label}
      </div>
      <div className="mt-1 font-mono-num text-lg font-bold text-slate-900 dark:text-slate-100">
        {value}
      </div>
      {hint && <div className="mt-0.5 text-[11px] text-slate-500">{hint}</div>}
    </div>
  );
}

function signedOrDash(cents: number): string {
  return cents === 0 ? '—' : formatMoney(cents, { showSign: true });
}

/**
 * One account's balance history, reconciled period by period against its transfers and
 * activity, with warnings where the balance moved more than the records explain.
 */
export function AccountDetailView({
  accountId,
  onBack,
  onOpenTransactions,
}: AccountDetailViewProps) {
  const [detail, setDetail] = useState<AccountDetail | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setDetail(null);
    setError(null);
    api
      .getAccountDetail(accountId)
      .then((d) => {
        if (!cancelled) setDetail(d);
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Failed loading account');
      });
    return () => {
      cancelled = true;
    };
  }, [accountId]);

  const backButton = (
    <button
      type="button"
      onClick={onBack}
      className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-xs font-semibold text-slate-500 hover:bg-slate-100 hover:text-slate-800 dark:hover:bg-slate-800 dark:hover:text-slate-200"
    >
      <ArrowLeft className="h-4 w-4" />
      Back to Net Worth
    </button>
  );

  if (error) {
    return (
      <div className="space-y-4">
        {backButton}
        <div
          role="alert"
          className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-3 text-xs text-rose-500"
        >
          {error}
        </div>
      </div>
    );
  }
  if (!detail) {
    return (
      <div className="space-y-4">
        {backButton}
        <div className="py-16 text-center text-sm text-slate-500">Loading account…</div>
      </div>
    );
  }

  const { account } = detail;
  const isLiability = account.account_class === 'liability';
  const residualLabel = detail.is_investment ? 'Growth' : 'Unexplained';
  const first = detail.snapshots[0];
  const chartColor = isLiability ? '#f43f5e' : '#6366f1';
  const chartData = detail.snapshots.map((s) => ({
    date: s.date,
    label: shortDate(s.date),
    balance: Number((s.balance_cents / 100).toFixed(2)),
    source: SOURCE_LABELS[s.source] ?? s.source,
  }));

  const residualCell = (p: ReconciledPeriod) => (
    <span
      className={
        p.warning
          ? 'font-semibold text-amber-600 dark:text-amber-400'
          : 'text-slate-700 dark:text-slate-300'
      }
    >
      {signedOrDash(p.unexplained_cents)}
    </span>
  );

  return (
    <div className="space-y-6">
      <div className="space-y-2">
        {backButton}
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="text-2xl font-bold tracking-tight">
              {account.name}{' '}
              {account.last_four && (
                <span className="font-mono-num text-base font-medium text-slate-500">
                  ••{account.last_four}
                </span>
              )}
            </h1>
            <p className="text-sm text-slate-500 dark:text-slate-400">
              {account.institution || 'Manual'} • {accountTypeLabel(account.account_type)}
              {account.balance_updated_at ? ` • Balance as of ${account.balance_updated_at}` : ''}
            </p>
          </div>
          <div className="flex items-center gap-3">
            <span
              className={`font-mono-num text-2xl font-bold ${isLiability ? 'text-rose-500' : 'text-slate-900 dark:text-slate-100'}`}
            >
              {formatMoney(account.current_balance_cents)}
            </span>
            {onOpenTransactions && detail.transaction_count > 0 && (
              <button
                type="button"
                onClick={onOpenTransactions}
                className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-semibold hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
              >
                <ArrowLeftRight className="h-4 w-4" />
                {detail.transaction_count} transaction{detail.transaction_count === 1 ? '' : 's'}
              </button>
            )}
          </div>
        </div>
      </div>

      {detail.warnings.length > 0 && (
        <div className="space-y-1.5 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-xs text-amber-700 dark:text-amber-300">
          {detail.warnings.map((w) => (
            <div key={`${w.start_date}-${w.end_date}`} className="flex items-start gap-2">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
              <span>
                <strong>
                  {shortDate(w.start_date)} – {shortDate(w.end_date)}:
                </strong>{' '}
                {formatMoney(Math.abs(w.unexplained_cents))} unexplained. {w.message}
              </span>
            </div>
          ))}
        </div>
      )}

      {first && (
        <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
          <Stat
            label="Transfers in"
            value={formatMoney(detail.total_transfers_in_cents)}
            hint={`Since ${shortDate(first.date)}`}
          />
          <Stat label="Transfers out" value={formatMoney(detail.total_transfers_out_cents)} />
          <Stat
            label={isLiability ? 'Charges & interest' : 'Other activity'}
            value={signedOrDash(detail.total_other_activity_cents)}
            hint={
              detail.transaction_count > 0
                ? 'Non-transfer transactions'
                : 'No transactions in this account'
            }
          />
          <Stat
            label={residualLabel}
            value={signedOrDash(detail.total_unexplained_cents)}
            hint={
              detail.is_investment
                ? 'Change not from money moved in or out'
                : 'Should be near $0 when records are complete'
            }
          />
        </div>
      )}

      <div className="rounded-2xl border border-slate-200 bg-white p-5 dark:border-slate-800 dark:bg-slate-900">
        <h2 className="mb-3 text-sm font-semibold">
          {isLiability ? 'Balance owed' : 'Balance'} history
        </h2>
        {chartData.length < 2 ? (
          <p className="py-10 text-center text-xs text-slate-500">
            {chartData.length === 0
              ? 'No balance snapshots yet.'
              : 'Only one balance snapshot so far; import another statement to see a trend.'}
          </p>
        ) : (
          <div className="h-64 w-full">
            <ResponsiveContainer width="100%" height="100%">
              <AreaChart data={chartData} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
                <defs>
                  <linearGradient id="gradAccountBalance" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="5%" stopColor={chartColor} stopOpacity={0.35} />
                    <stop offset="95%" stopColor={chartColor} stopOpacity={0.03} />
                  </linearGradient>
                </defs>
                <CartesianGrid
                  strokeDasharray="3 3"
                  stroke="rgba(148,163,184,0.12)"
                  vertical={false}
                />
                <XAxis
                  dataKey="label"
                  minTickGap={28}
                  tick={{ fill: '#94a3b8', fontSize: 11 }}
                  axisLine={false}
                  tickLine={false}
                />
                <YAxis
                  tick={{ fill: '#94a3b8', fontSize: 11 }}
                  axisLine={false}
                  tickLine={false}
                  width={56}
                  tickFormatter={(v) =>
                    `$${Math.abs(v) >= 1000 ? `${(v / 1000).toFixed(Math.abs(v) >= 10000 ? 0 : 1)}k` : v}`
                  }
                />
                <Tooltip
                  content={
                    <ChartMoneyTooltip
                      titleFormatter={(_, payload) => {
                        const row = payload[0]?.payload as
                          { label: string; source: string } | undefined;
                        return row ? `${row.label} · ${row.source}` : '';
                      }}
                    />
                  }
                />
                <Area
                  type="linear"
                  dataKey="balance"
                  name={isLiability ? 'Owed' : 'Balance'}
                  stroke={chartColor}
                  strokeWidth={2}
                  fill="url(#gradAccountBalance)"
                  dot={chartData.length <= 24 ? { r: 3, strokeWidth: 0, fill: chartColor } : false}
                  activeDot={{ r: 5 }}
                />
              </AreaChart>
            </ResponsiveContainer>
          </div>
        )}
      </div>

      {detail.periods.length > 0 && (
        <div className="rounded-2xl border border-slate-200 bg-white p-5 dark:border-slate-800 dark:bg-slate-900">
          <h2 className="text-sm font-semibold">Where the balance went</h2>
          <p className="mb-3 mt-0.5 text-[11px] text-slate-500">
            Each balance change split into transfers, other transactions, and{' '}
            {detail.is_investment
              ? 'growth (market movement and income kept in the account).'
              : 'anything left unexplained, which points to missing records.'}
          </p>
          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead className="text-left text-[11px] uppercase tracking-wide text-slate-500">
                <tr>
                  <th className="py-2 pr-3 font-semibold">Period</th>
                  <th className="px-3 py-2 text-right font-semibold">Balance</th>
                  <th className="px-3 py-2 text-right font-semibold">Change</th>
                  <th className="px-3 py-2 text-right font-semibold">Transfers in</th>
                  <th className="px-3 py-2 text-right font-semibold">Transfers out</th>
                  <th className="px-3 py-2 text-right font-semibold">
                    {isLiability ? 'Charges' : 'Activity'}
                  </th>
                  <th className="py-2 pl-3 text-right font-semibold">{residualLabel}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 font-mono-num dark:divide-slate-800">
                {detail.periods.map((p) => (
                  <tr
                    key={`${p.start_date}-${p.end_date}`}
                    className={p.warning ? 'bg-amber-500/5' : undefined}
                    title={p.warning ?? undefined}
                  >
                    <td className="whitespace-nowrap py-2 pr-3 font-sans text-slate-600 dark:text-slate-300">
                      {p.warning && (
                        <AlertTriangle className="mr-1 inline h-3.5 w-3.5 text-amber-500" />
                      )}
                      {shortDate(p.start_date)} – {shortDate(p.end_date)}
                    </td>
                    <td className="px-3 py-2 text-right">{formatMoney(p.end_balance_cents)}</td>
                    <td className="px-3 py-2 text-right">{signedOrDash(p.change_cents)}</td>
                    <td className="px-3 py-2 text-right">
                      {p.transfers_in_cents ? formatMoney(p.transfers_in_cents) : '—'}
                    </td>
                    <td className="px-3 py-2 text-right">
                      {p.transfers_out_cents ? formatMoney(p.transfers_out_cents) : '—'}
                    </td>
                    <td className="px-3 py-2 text-right">{signedOrDash(p.other_activity_cents)}</td>
                    <td className="py-2 pl-3 text-right">{residualCell(p)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      <div className="rounded-2xl border border-slate-200 bg-white p-5 dark:border-slate-800 dark:bg-slate-900">
        <h2 className="mb-3 text-sm font-semibold">Transfers</h2>
        {detail.transfers.length === 0 ? (
          <p className="py-4 text-center text-xs text-slate-500">
            No linked transfers yet. Link them from the Transactions page, or import statement
            activity from Documents.
          </p>
        ) : (
          <table className="w-full text-xs">
            <thead className="text-left text-[11px] uppercase tracking-wide text-slate-500">
              <tr>
                <th className="py-2 pr-3 font-semibold">Date</th>
                <th className="px-3 py-2 font-semibold">Type</th>
                <th className="px-3 py-2 font-semibold">From / to</th>
                <th className="py-2 pl-3 text-right font-semibold">Amount</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {detail.transfers.map((t) => {
                const incoming = t.to_account_id === account.id;
                return (
                  <tr key={t.id}>
                    <td className="whitespace-nowrap py-2 pr-3 text-slate-600 dark:text-slate-300">
                      {t.transfer_date}
                    </td>
                    <td className="px-3 py-2">{TRANSFER_KIND_LABELS[t.kind]}</td>
                    <td className="px-3 py-2 text-slate-600 dark:text-slate-300">
                      {incoming ? `← ${t.from_account_name}` : `→ ${t.to_account_name}`}
                    </td>
                    <td
                      className={`py-2 pl-3 text-right font-mono-num font-semibold ${incoming ? 'text-emerald-600 dark:text-emerald-400' : 'text-slate-700 dark:text-slate-200'}`}
                    >
                      {formatMoney(incoming ? t.amount_cents : -t.amount_cents, { showSign: true })}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
