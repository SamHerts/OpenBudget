import { useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { formatMoney, formatPct } from '../../lib/format';
import type { AccountReturn, ReturnsRange, ReturnsReport } from '../../lib/types';

const RANGES: { key: ReturnsRange; label: string }[] = [
  { key: 'ytd', label: 'YTD' },
  { key: '12m', label: '12M' },
  { key: 'all', label: 'All' },
];

const FLOW_SOURCE_NOTES: Record<string, string> = {
  ledger: 'Deposits and withdrawals from linked transfers',
  statements: 'Contributions reported on statements (e.g. payroll)',
  none: 'No deposits or withdrawals recorded: all change counts as growth',
};

function shortDate(iso: string): string {
  if (!iso) return '';
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    year: '2-digit',
  });
}

function ReturnRow({ r, total = false }: { r: AccountReturn; total?: boolean }) {
  const tone =
    r.return_pct === null
      ? 'text-slate-500'
      : r.growth_cents >= 0
        ? 'text-emerald-600 dark:text-emerald-400'
        : 'text-rose-500 dark:text-rose-400';
  return (
    <tr className={total ? 'border-t-2 border-slate-200 font-semibold dark:border-slate-700' : ''}>
      <td className="py-2 pr-3">
        <div className={total ? '' : 'font-medium text-slate-800 dark:text-slate-100'}>
          {r.account_name}
        </div>
        <div
          className="text-[11px] font-normal text-slate-500"
          title={FLOW_SOURCE_NOTES[r.flow_source]}
        >
          {shortDate(r.start_date)} – {shortDate(r.end_date)}
          {r.flow_source === 'statements' && ' · statement contributions'}
          {r.flow_source === 'none' && ' · no transfers recorded'}
        </div>
      </td>
      <td className="px-3 py-2 text-right">{formatMoney(r.start_value_cents)}</td>
      <td className="px-3 py-2 text-right">
        {r.contributions_cents ? formatMoney(r.contributions_cents) : '—'}
      </td>
      <td className="px-3 py-2 text-right">
        {r.withdrawals_cents ? formatMoney(-r.withdrawals_cents) : '—'}
      </td>
      <td className="px-3 py-2 text-right">{formatMoney(r.end_value_cents)}</td>
      <td className={`px-3 py-2 text-right ${tone}`}>
        {formatMoney(r.growth_cents, { showSign: true })}
      </td>
      <td className={`py-2 pl-3 text-right ${tone}`}>
        {r.return_pct === null ? '—' : formatPct(r.return_pct, true)}
      </td>
    </tr>
  );
}

/**
 * Growth and return per investment account net of money moved in and out: what the market
 * earned, not what was deposited. Uses a Modified Dietz return, which weights each deposit
 * by how long it was invested.
 */
export function ReturnsCard() {
  const [range, setRange] = useState<ReturnsRange>('ytd');
  const [report, setReport] = useState<ReturnsReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setError(null);
    api
      .investmentReturns(range)
      .then((r) => {
        if (!cancelled) setReport(r);
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Failed loading returns');
      });
    return () => {
      cancelled = true;
    };
  }, [range]);

  return (
    <div
      data-ai-target="investments-returns"
      className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
    >
      <div className="mb-3 flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold">Returns After Contributions</h2>
          <p className="text-xs text-slate-500">
            Growth = ending value − starting value − money deposited + money withdrawn. Rates are
            Modified Dietz, weighting each deposit by how long it was invested.
          </p>
        </div>
        <div
          role="group"
          aria-label="Returns range"
          className="flex gap-1 rounded-xl bg-slate-100 p-1 text-xs dark:bg-slate-800"
        >
          {RANGES.map((opt) => (
            <button
              key={opt.key}
              type="button"
              aria-pressed={range === opt.key}
              onClick={() => setRange(opt.key)}
              className={`rounded-lg px-3 py-1 font-semibold ${
                range === opt.key
                  ? 'bg-white text-slate-900 shadow-sm dark:bg-slate-950 dark:text-white'
                  : 'text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
              }`}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      {error && <p className="text-xs text-rose-500">{error}</p>}
      {!error && !report && <p className="py-6 text-center text-xs text-slate-500">Loading…</p>}
      {report && report.accounts.length === 0 && (
        <p className="py-6 text-center text-xs text-slate-500">
          No investment account has balance history yet.
        </p>
      )}
      {report && report.accounts.length > 0 && (
        <div className="overflow-x-auto">
          <table className="w-full font-mono-num text-xs">
            <thead className="text-left font-sans text-[11px] uppercase tracking-wide text-slate-500">
              <tr>
                <th className="py-2 pr-3 font-semibold">Account</th>
                <th className="px-3 py-2 text-right font-semibold">Start</th>
                <th className="px-3 py-2 text-right font-semibold">Deposited</th>
                <th className="px-3 py-2 text-right font-semibold">Withdrawn</th>
                <th className="px-3 py-2 text-right font-semibold">End</th>
                <th className="px-3 py-2 text-right font-semibold">Growth</th>
                <th className="py-2 pl-3 text-right font-semibold">Return</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 font-sans dark:divide-slate-800">
              {report.accounts.map((r) => (
                <ReturnRow key={r.account_id} r={r} />
              ))}
              {report.total && <ReturnRow r={report.total} total />}
            </tbody>
          </table>
        </div>
      )}
      {report?.accounts.some((r) => r.start_date > (report.from_date ?? '')) &&
        report.from_date && (
          <p className="mt-2 text-[11px] text-slate-500">
            Accounts whose history starts after {shortDate(report.from_date)} are measured from
            their first balance.
          </p>
        )}
    </div>
  );
}
