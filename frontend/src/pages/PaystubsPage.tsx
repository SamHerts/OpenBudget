import React, { useCallback, useEffect, useState } from 'react';
import {
  Banknote,
  FileText,
  Landmark,
  PiggyBank,
  Plus,
  Receipt,
  Trash2,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import { formatMoney, formatPct, todayDateKey } from '../lib/format';
import type { Paystub, PaystubsViewIntent, PaystubYtdSummary } from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import { Modal } from '../components/Modal';
import { MoneyInput } from '../components/MoneyInput';
import { PaystubTrendChart, PaystubYtdBreakdownChart } from '../components/charts/TaxPaystubCharts';

interface PaystubsPageProps {
  viewIntent?: PaystubsViewIntent | null;
  intentVersion?: number;
  onYearChanged?: (year: number) => void;
}

const PAYSTUB_MONEY_FIELDS = [
  ['Gross Pay ($)', 'gross_pay_cents'],
  ['Net Pay ($)', 'net_pay_cents'],
  ['Federal Tax ($)', 'federal_tax_cents'],
  ['State Tax ($)', 'state_tax_cents'],
  ['Social Security ($)', 'fica_tax_cents'],
  ['Medicare ($)', 'medicare_tax_cents'],
  ['401(k) Contrib ($)', 'retirement_401k_cents'],
  ['HSA Contrib ($)', 'hsa_cents'],
  ['Health Ins. ($)', 'health_insurance_cents'],
  ['Employer Match ($)', 'employer_match_cents'],
] as const;

function createEmptyPaystubForm() {
  return {
    pay_date: todayDateKey(),
    employer: '',
    gross_pay_cents: 0,
    net_pay_cents: 0,
    federal_tax_cents: 0,
    state_tax_cents: 0,
    fica_tax_cents: 0,
    medicare_tax_cents: 0,
    retirement_401k_cents: 0,
    hsa_cents: 0,
    health_insurance_cents: 0,
    employer_match_cents: 0,
  };
}

export function PaystubsPage({
  viewIntent,
  intentVersion = 0,
  onYearChanged,
}: PaystubsPageProps) {
  const [year, setYear] = useState(() => viewIntent?.year ?? new Date().getFullYear());
  const [chartMode, setChartMode] = useState<'breakdown' | 'trend'>(
    () => viewIntent?.chartMode ?? 'breakdown'
  );
  const [paystubs, setPaystubs] = useState<Paystub[]>([]);
  const [summary, setSummary] = useState<PaystubYtdSummary | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [modalError, setModalError] = useState<string | null>(null);

  useEffect(() => {
    if (viewIntent?.year !== undefined) setYear(viewIntent.year);
    if (viewIntent?.chartMode !== undefined) setChartMode(viewIntent.chartMode);
  }, [intentVersion, viewIntent]);

  useEffect(() => {
    onYearChanged?.(year);
  }, [year, onYearChanged]);

  const [form, setForm] = useState(createEmptyPaystubForm);

  const load = useCallback(async () => {
    try {
      const [list, sum] = await Promise.all([api.listPaystubs(year), api.paystubsSummary(year)]);
      setPaystubs(list);
      setSummary(sum);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading paystubs');
    }
  }, [year]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitting(true);
    setModalError(null);
    try {
      await api.createPaystub(form);
      setAddOpen(false);
      setForm(createEmptyPaystubForm());
      await load();
    } catch (err) {
      setModalError(err instanceof Error ? err.message : 'Failed saving paystub');
    } finally {
      setSubmitting(false);
    }
  };

  const handleDelete = async (id: string) => {
    setError(null);
    try {
      await api.deletePaystub(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting paystub');
    }
  };

  const breakdownData = summary
    ? [
        { name: 'Net Take-Home', value: summary.net_pay_cents / 100, color: '#10b981' },
        { name: 'Federal Tax', value: summary.federal_tax_cents / 100, color: '#f43f5e' },
        { name: 'State Tax', value: summary.state_tax_cents / 100, color: '#fb7185' },
        {
          name: 'FICA + Med',
          value: (summary.fica_tax_cents + summary.medicare_tax_cents) / 100,
          color: '#f59e0b',
        },
        { name: '401(k)', value: summary.retirement_401k_cents / 100, color: '#6366f1' },
        { name: 'HSA', value: summary.hsa_cents / 100, color: '#0ea5e9' },
        { name: 'Health Ins.', value: summary.health_insurance_cents / 100, color: '#8b5cf6' },
      ].filter((d) => d.value > 0)
    : [];

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Paystubs &amp; Compensation</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Track gross pay, tax withholdings, 401(k)/HSA contributions, and employer match
          </p>
        </div>
        <div className="flex items-center gap-2">
          <select
            value={year}
            onChange={(e) => setYear(Number(e.target.value))}
            className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-semibold dark:border-slate-800 dark:bg-slate-900"
          >
            {[0, 1, 2, 3].map((offset) => {
              const y = new Date().getFullYear() - offset;
              return (
                <option key={y} value={y}>
                  {y} YTD
                </option>
              );
            })}
          </select>
          <button
            onClick={() => {
              setModalError(null);
              setAddOpen(true);
            }}
            className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-4 w-4" />
            Add Paystub
          </button>
        </div>
      </div>

      {error && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-400">
          <span>{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="rounded p-0.5 hover:bg-rose-500/20"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {summary && (
        <>
          <div data-ai-target="paystubs-kpis" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
            <KpiCard
              label={`${year} Gross Pay`}
              value={formatMoney(summary.gross_pay_cents)}
              subtext={`${summary.paystub_count} paystubs logged`}
              icon={<Banknote className="h-4 w-4" />}
              accent="indigo"
            />
            <KpiCard
              label={`${year} Net Take-Home`}
              value={formatMoney(summary.net_pay_cents)}
              subtext={`Take-home ratio: ${formatPct(summary.take_home_rate_pct)}`}
              icon={<Landmark className="h-4 w-4" />}
              accent="emerald"
            />
            <KpiCard
              label="Total Taxes Paid"
              value={formatMoney(summary.total_taxes_cents)}
              subtext={`Effective tax rate: ${formatPct(summary.effective_tax_rate_pct)}`}
              icon={<Receipt className="h-4 w-4" />}
              accent="rose"
            />
            <KpiCard
              label="Retirement + HSA Saved"
              value={formatMoney(
                summary.retirement_401k_cents + summary.hsa_cents + summary.employer_match_cents
              )}
              subtext={`401k ${formatMoney(summary.retirement_401k_cents, { compact: true })} • Match ${formatMoney(summary.employer_match_cents, { compact: true })} • HSA ${formatMoney(summary.hsa_cents, { compact: true })}`}
              icon={<PiggyBank className="h-4 w-4" />}
              accent="sky"
            />
          </div>

          {(breakdownData.length > 0 || paystubs.length > 0) && (
            <div
              data-ai-target="paystubs-chart"
              className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
            >
              <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">
                    {chartMode === 'breakdown'
                      ? `Where Every Gross Dollar Went (${year})`
                      : `Per-Paycheck Breakdown Trend (${year})`}
                  </h2>
                  <p className="text-xs text-slate-500">
                    {chartMode === 'breakdown'
                      ? `Aggregated across ${summary.paystub_count} pay periods`
                      : 'Net take-home, taxes, and 401(k)/HSA contributions by pay date'}
                  </p>
                </div>
                <div className="flex gap-1 rounded-xl border border-slate-200 p-1 dark:border-slate-800">
                  <button
                    type="button"
                    onClick={() => setChartMode('breakdown')}
                    className={`rounded-lg px-2.5 py-1 text-xs font-semibold transition ${
                      chartMode === 'breakdown'
                        ? 'bg-indigo-600 text-white'
                        : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                    }`}
                  >
                    YTD Split
                  </button>
                  <button
                    type="button"
                    onClick={() => setChartMode('trend')}
                    className={`rounded-lg px-2.5 py-1 text-xs font-semibold transition ${
                      chartMode === 'trend'
                        ? 'bg-indigo-600 text-white'
                        : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                    }`}
                  >
                    By Paycheck
                  </button>
                </div>
              </div>
              {chartMode === 'breakdown' ? (
                <PaystubYtdBreakdownChart data={breakdownData} />
              ) : (
                <PaystubTrendChart paystubs={paystubs} />
              )}
            </div>
          )}
        </>
      )}

      {/* Paystub History Table */}
      <div
        data-ai-target="paystubs-history"
        className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <th className="px-4 py-3">Pay Date</th>
                <th className="px-4 py-3">Employer</th>
                <th className="px-4 py-3 text-right">Gross</th>
                <th className="px-4 py-3 text-right">Taxes</th>
                <th className="px-4 py-3 text-right">401(k) / HSA</th>
                <th className="px-4 py-3 text-right">ER Match</th>
                <th className="px-4 py-3 text-right">Net Pay</th>
                <th className="px-4 py-3 text-right">Doc</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
              {paystubs.length === 0 ? (
                <tr>
                  <td colSpan={8} className="px-4 py-10 text-center text-slate-500">
                    No paystubs recorded for {year}. Drop a paystub PDF in the Inbox or add one
                    manually!
                  </td>
                </tr>
              ) : (
                paystubs.map((p) => {
                  const taxes =
                    p.federal_tax_cents +
                    p.state_tax_cents +
                    p.fica_tax_cents +
                    p.medicare_tax_cents;
                  return (
                    <tr
                      key={p.id}
                      data-ai-target={`paystub-${p.id}`}
                      className="hover:bg-slate-50 dark:hover:bg-slate-800/40"
                    >
                      <td className="px-4 py-3 font-mono-num">{p.pay_date}</td>
                      <td className="px-4 py-3 font-semibold">{p.employer}</td>
                      <td className="px-4 py-3 text-right font-mono-num">
                        {formatMoney(p.gross_pay_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-rose-400">
                        -{formatMoney(taxes)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-indigo-400">
                        {formatMoney(p.retirement_401k_cents + p.hsa_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-sky-400">
                        +{formatMoney(p.employer_match_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num font-bold text-emerald-400">
                        {formatMoney(p.net_pay_cents)}
                      </td>
                      <td className="px-4 py-3 text-right">
                        <div className="inline-flex items-center gap-2">
                          {p.document_id && (
                            <a
                              href={`/api/v1/inbox/${p.document_id}/file`}
                              target="_blank"
                              rel="noreferrer"
                              className="text-indigo-400 hover:text-indigo-300"
                            >
                              <FileText className="h-3.5 w-3.5" />
                            </a>
                          )}
                          <button
                            onClick={() => void handleDelete(p.id)}
                            className="text-slate-400 hover:text-rose-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Add Manual Paystub Modal */}
      <Modal open={addOpen} onClose={() => setAddOpen(false)} title="Log Paystub" maxWidth="max-w-2xl">
        <form onSubmit={handleCreate} className="space-y-4">
          {modalError && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
              {modalError}
            </div>
          )}
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs text-slate-400">Employer *</label>
              <input
                type="text"
                required
                value={form.employer}
                onChange={(e) => setForm({ ...form, employer: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs text-slate-400">Pay Date *</label>
              <input
                type="date"
                required
                value={form.pay_date}
                onChange={(e) => setForm({ ...form, pay_date: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>
          <div className="grid gap-3 sm:grid-cols-3">
            {PAYSTUB_MONEY_FIELDS.map(([label, key]) => (
              <div key={key}>
                <label className="mb-1 block text-[11px] text-slate-400">{label}</label>
                <MoneyInput
                  valueCents={form[key]}
                  onChangeCents={(cents) => setForm({ ...form, [key]: cents })}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                />
              </div>
            ))}
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setAddOpen(false)}
              className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={submitting}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              {submitting ? 'Saving...' : 'Save Paystub'}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
