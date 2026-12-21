import React, { useCallback, useEffect, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  FileText,
  Landmark,
  Percent,
  Plus,
  Receipt,
  ShieldCheck,
  Trash2,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import { formatMoney, formatPct } from '../lib/format';
import type { TaxesOverviewResponse } from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import { Modal } from '../components/Modal';
import { IntegerInput, MoneyInput } from '../components/MoneyInput';
import { TaxYoyAgiChart } from '../components/charts/TaxPaystubCharts';

const W2_MONEY_FIELDS = [
  ['Box 1 Wages ($)', 'box1_wages_cents'],
  ['Box 2 Federal Tax Withheld ($)', 'box2_fed_tax_cents'],
  ['Box 4 Social Security Tax ($)', 'box4_ss_tax_cents'],
  ['Box 6 Medicare Tax ($)', 'box6_medicare_tax_cents'],
  ['Box 12 D Trad 401(k) ($)', 'box12_401k_trad_cents'],
  ['Box 12 AA Roth 401(k) ($)', 'box12_401k_roth_cents'],
  ['Box 12 W HSA ($)', 'box12_hsa_cents'],
  ['Box 17 State Tax ($)', 'box17_state_tax_cents'],
] as const;

const RETURN_MONEY_FIELDS = [
  ['Line 9 Total Income ($)', 'total_income_cents'],
  ['Line 11 AGI ($)', 'agi_cents'],
  ['Line 12 Deductions ($)', 'deduction_cents'],
  ['Line 15 Taxable Income ($)', 'taxable_income_cents'],
  ['Line 24 Total Federal Tax ($)', 'total_tax_cents'],
  ['Line 33 Total Payments ($)', 'total_payments_cents'],
  ['Line 34 Refund ($)', 'refund_cents'],
  ['Line 37 Amount Owed ($)', 'amount_owed_cents'],
] as const;

function createEmptyW2Form() {
  return {
    tax_year: new Date().getFullYear() - 1,
    employer: '',
    box1_wages_cents: 0,
    box2_fed_tax_cents: 0,
    box4_ss_tax_cents: 0,
    box6_medicare_tax_cents: 0,
    box12_401k_trad_cents: 0,
    box12_401k_roth_cents: 0,
    box12_hsa_cents: 0,
    box17_state_tax_cents: 0,
  };
}

function createEmptyReturnForm() {
  return {
    tax_year: new Date().getFullYear() - 1,
    filing_status: 'married_filing_jointly',
    deduction_type: 'standard',
    total_income_cents: 0,
    agi_cents: 0,
    deduction_cents: 0,
    taxable_income_cents: 0,
    total_tax_cents: 0,
    total_payments_cents: 0,
    refund_cents: 0,
    amount_owed_cents: 0,
    state_tax_cents: 0,
  };
}

export function TaxesPage() {
  const [data, setData] = useState<TaxesOverviewResponse | null>(null);
  const [w2Modal, setW2Modal] = useState(false);
  const [retModal, setRetModal] = useState(false);
  const [savingW2, setSavingW2] = useState(false);
  const [savingReturn, setSavingReturn] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [modalError, setModalError] = useState<string | null>(null);

  const [w2Form, setW2Form] = useState(createEmptyW2Form);
  const [retForm, setRetForm] = useState(createEmptyReturnForm);

  const load = useCallback(async () => {
    try {
      const res = await api.taxesOverview();
      setData(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading tax overview');
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const handleCreateW2 = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingW2(true);
    setModalError(null);
    try {
      await api.createW2(w2Form);
      setW2Modal(false);
      setW2Form(createEmptyW2Form());
      await load();
    } catch (err) {
      setModalError(err instanceof Error ? err.message : 'Failed saving W-2');
    } finally {
      setSavingW2(false);
    }
  };

  const handleSaveReturn = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingReturn(true);
    setModalError(null);
    try {
      await api.upsertTaxReturn(retForm);
      setRetModal(false);
      setRetForm(createEmptyReturnForm());
      await load();
    } catch (err) {
      setModalError(err instanceof Error ? err.message : 'Failed saving tax return');
    } finally {
      setSavingReturn(false);
    }
  };

  const handleDeleteW2 = async (id: string) => {
    setError(null);
    try {
      await api.deleteW2(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting W-2');
    }
  };

  const handleDeleteReturn = async (id: string) => {
    setError(null);
    try {
      await api.deleteTaxReturn(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting tax return');
    }
  };

  const latestReturn = data?.returns[0] ?? null;
  const chartData =
    data?.returns
      .slice()
      .reverse()
      .map((r) => ({
        year: String(r.tax_year),
        agi: r.agi_cents / 100,
        totalTax: r.total_tax_cents / 100,
      })) ?? [];

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">
            Taxes — W-2s &amp; Form 1040 Returns
          </h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Track year-over-year AGI, true effective tax rate, IRS retirement/HSA limits, and
            paystub reconciliation — 100% local &amp; blocked from cloud AI
          </p>
        </div>

        <div className="flex flex-wrap gap-2">
          <button
            onClick={() => {
              setModalError(null);
              setW2Modal(true);
            }}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100 dark:hover:bg-slate-800"
          >
            <Plus className="h-4 w-4" /> Log W-2
          </button>
          <button
            onClick={() => {
              setModalError(null);
              setRetModal(true);
            }}
            className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-4 w-4" /> Log Form 1040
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

      {/* Privacy badge */}
      <div className="flex items-center gap-2.5 rounded-2xl border border-emerald-500/25 bg-emerald-500/8 px-4 py-3 text-xs text-emerald-300">
        <ShieldCheck className="h-4 w-4 shrink-0 text-emerald-400" />
        <span>
          <strong>Privacy Guardrail Active:</strong> SSNs are automatically redacted from stored
          extracted text, and W-2 / Form 1040 files are hard-blocked from optional Gemini cloud AI.
        </span>
      </div>

      {/* KPI Row */}
      <div data-ai-target="taxes-kpis" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <KpiCard
          label={latestReturn ? `${latestReturn.tax_year} AGI (Line 11)` : 'Latest AGI'}
          value={latestReturn ? formatMoney(latestReturn.agi_cents) : '—'}
          subtext={
            latestReturn
              ? `Taxable income: ${formatMoney(latestReturn.taxable_income_cents)}`
              : 'Drop a Form 1040 PDF in Inbox or log manually'
          }
          icon={<Landmark className="h-4 w-4" />}
          accent="indigo"
        />
        <KpiCard
          label="True Effective Fed Tax Rate"
          value={latestReturn ? formatPct(latestReturn.effective_tax_rate_pct) : '—'}
          subtext="Line 24 Total Tax ÷ Line 11 AGI"
          icon={<Percent className="h-4 w-4" />}
          accent="rose"
        />
        <KpiCard
          label="Total Federal Tax Paid"
          value={latestReturn ? formatMoney(latestReturn.total_tax_cents) : '—'}
          subtext={
            latestReturn
              ? `Withheld/Paid: ${formatMoney(latestReturn.total_payments_cents)}`
              : '—'
          }
          icon={<Receipt className="h-4 w-4" />}
          accent="amber"
        />
        <KpiCard
          label="Refund / Balance Due"
          value={
            latestReturn
              ? latestReturn.refund_cents > 0
                ? `+${formatMoney(latestReturn.refund_cents)}`
                : latestReturn.amount_owed_cents > 0
                  ? `-${formatMoney(latestReturn.amount_owed_cents)}`
                  : '$0.00'
              : '—'
          }
          subtext={
            latestReturn
              ? latestReturn.refund_cents > 0
                ? 'Federal refund'
                : latestReturn.amount_owed_cents > 0
                  ? 'Amount owed at filing'
                  : 'Break-even'
              : '—'
          }
          icon={<CheckCircle2 className="h-4 w-4" />}
          accent="emerald"
        />
      </div>

      {/* YoY AGI vs Tax Chart */}
      {chartData.length > 0 && (
        <div
          data-ai-target="taxes-chart"
          className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
        >
          <h2 className="mb-3 text-base font-semibold">Year-over-Year AGI vs. Total Federal Tax</h2>
          <TaxYoyAgiChart data={chartData} />
        </div>
      )}

      {/* Retirement / HSA withdrawals: each comes with a 1099-R or 1099-SA */}
      {data && data.retirement_withdrawals.length > 0 && (
        <div
          data-ai-target="taxes-retirement-withdrawals"
          className="rounded-2xl border border-amber-300/60 bg-amber-50/60 p-5 dark:border-amber-500/30 dark:bg-amber-500/5"
        >
          <h2 className="flex items-center gap-2 text-base font-semibold">
            <AlertTriangle className="h-4 w-4 text-amber-600 dark:text-amber-400" />
            Retirement &amp; HSA Withdrawals
          </h2>
          <p className="mt-1 text-xs text-slate-600 dark:text-slate-400">
            Transfers out of retirement accounts and HSAs. Each should come with a tax form; check
            whether it is taxable or penalized when you file.
          </p>
          <div className="mt-3 space-y-3">
            {Array.from(
              data.retirement_withdrawals.reduce((byYear, w) => {
                const year = w.transfer_date.slice(0, 4);
                byYear.set(year, [...(byYear.get(year) ?? []), w]);
                return byYear;
              }, new Map<string, TaxesOverviewResponse['retirement_withdrawals']>()),
            ).map(([year, rows]) => (
              <div key={year}>
                <div className="flex items-baseline justify-between text-sm font-semibold">
                  <span>{year}</span>
                  <span className="font-mono-num">
                    {formatMoney(rows.reduce((sum, w) => sum + w.amount_cents, 0))}
                  </span>
                </div>
                <ul className="mt-1 space-y-1">
                  {rows.map((w) => (
                    <li key={w.transfer_id} className="text-xs" title={w.note}>
                      <div className="flex items-baseline justify-between gap-3">
                        <span className="text-slate-700 dark:text-slate-300">
                          {w.transfer_date} · {w.from_account_name} → {w.to_account_name}
                          <span className="ml-2 rounded-full bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-amber-700 dark:text-amber-300">
                            {w.tax_form}
                          </span>
                        </span>
                        <span className="font-mono-num">{formatMoney(w.amount_cents)}</span>
                      </div>
                      <p className="text-[11px] text-slate-500">{w.note}</p>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Yearly IRS Limits + Paystub ↔ W-2 Reconciliation + Mortgage Interest */}
      {data && data.reconciliation.length > 0 && (
        <div data-ai-target="taxes-reconciliation" className="space-y-4">
          <h2 className="text-base font-semibold">
            Annual Contribution Limits &amp; Paystub ↔ W-2 Reconciliation
          </h2>
          <div className="grid gap-4 lg:grid-cols-2">
            {data.reconciliation.map((yr) => {
              const k401 =
                yr.w2_401k_total_cents > 0 ? yr.w2_401k_total_cents : yr.paystub_401k_cents;
              const hsa = yr.w2_hsa_cents > 0 ? yr.w2_hsa_cents : yr.paystub_hsa_cents;
              const k401Pct = Math.min((k401 / yr.irs_401k_limit_cents) * 100, 100);
              const hsaPct = Math.min((hsa / yr.irs_hsa_family_limit_cents) * 100, 100);

              return (
                <div
                  key={yr.tax_year}
                  data-ai-target={`taxes-year-${yr.tax_year}`}
                  className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
                >
                  <div className="mb-4 flex items-center justify-between">
                    <span className="font-mono-num text-base font-bold">{yr.tax_year}</span>
                    <span className="text-[11px] text-slate-500">
                      {yr.w2_count} W-2(s) • {yr.paystub_count} Paystub(s)
                    </span>
                  </div>

                  {/* 401k Progress */}
                  <div className="mb-3">
                    <div className="mb-1 flex justify-between text-xs">
                      <span className="text-slate-400">401(k) / Roth Savings Plan</span>
                      <span className="font-mono-num">
                        <strong>{formatMoney(k401)}</strong> /{' '}
                        <span className="text-slate-500">
                          {formatMoney(yr.irs_401k_limit_cents)}
                        </span>
                      </span>
                    </div>
                    <div className="h-2 overflow-hidden rounded-full bg-slate-800">
                      <div
                        className="h-full rounded-full bg-indigo-500"
                        style={{ width: `${k401Pct}%` }}
                      />
                    </div>
                  </div>

                  {/* HSA Progress */}
                  <div className="mb-4">
                    <div className="mb-1 flex justify-between text-xs">
                      <span className="text-slate-400">HSA Contributions</span>
                      <span className="font-mono-num">
                        <strong>{formatMoney(hsa)}</strong> /{' '}
                        <span className="text-slate-500">
                          {formatMoney(yr.irs_hsa_self_limit_cents)} self ·{' '}
                          {formatMoney(yr.irs_hsa_family_limit_cents)} family
                        </span>
                      </span>
                    </div>
                    <div className="h-2 overflow-hidden rounded-full bg-slate-800">
                      <div
                        className="h-full rounded-full bg-sky-500"
                        style={{ width: `${hsaPct}%` }}
                      />
                    </div>
                  </div>

                  {/* Cross-check metrics */}
                  <div className="grid grid-cols-2 gap-2 border-t border-slate-800 pt-3 text-[11px]">
                    <div>
                      <span className="text-slate-500">W-2 Fed Withheld:</span>{' '}
                      <span className="font-mono-num font-semibold">
                        {formatMoney(yr.w2_fed_withheld_cents)}
                      </span>
                    </div>
                    <div>
                      <span className="text-slate-500">Paystubs Fed Withheld:</span>{' '}
                      <span className="font-mono-num font-semibold">
                        {formatMoney(yr.paystub_fed_withheld_cents)}
                      </span>
                    </div>
                    {yr.mortgage_ytd_interest_cents > 0 && (
                      <div className="col-span-2 text-emerald-400">
                        Mortgage YTD Interest Paid (1098 est.):{' '}
                        <strong className="font-mono-num">
                          {formatMoney(yr.mortgage_ytd_interest_cents)}
                        </strong>
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* W-2 Forms Table */}
      <div
        data-ai-target="taxes-w2s"
        className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <div className="border-b border-slate-200 px-5 py-3.5 text-sm font-semibold dark:border-slate-800">
          W-2 Wage &amp; Tax Statements
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <th className="px-4 py-3">Year</th>
                <th className="px-4 py-3">Employer</th>
                <th className="px-4 py-3 text-right">Box 1 Wages</th>
                <th className="px-4 py-3 text-right">Box 2 Fed Tax</th>
                <th className="px-4 py-3 text-right">Box 12 401(k)</th>
                <th className="px-4 py-3 text-right">Box 12 HSA</th>
                <th className="px-4 py-3 text-right">Doc</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
              {!data || data.w2s.length === 0 ? (
                <tr>
                  <td colSpan={7} className="px-4 py-8 text-center text-slate-500">
                    No W-2s logged yet. Drop a W-2 PDF into Inbox or click &ldquo;Log W-2&rdquo;.
                  </td>
                </tr>
              ) : (
                data.w2s.map((w) => (
                  <tr key={w.id}>
                    <td className="px-4 py-3 font-mono-num font-bold">{w.tax_year}</td>
                    <td className="px-4 py-3 font-medium">{w.employer}</td>
                    <td className="px-4 py-3 text-right font-mono-num">
                      {formatMoney(w.box1_wages_cents)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num text-rose-400">
                      {formatMoney(w.box2_fed_tax_cents)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num text-indigo-400">
                      {formatMoney(w.box12_401k_trad_cents + w.box12_401k_roth_cents)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num text-sky-400">
                      {formatMoney(w.box12_hsa_cents)}
                    </td>
                    <td className="px-4 py-3 text-right">
                      <div className="inline-flex items-center gap-2">
                        {w.document_id && (
                          <a
                            href={`/api/v1/inbox/${w.document_id}/file`}
                            target="_blank"
                            rel="noreferrer"
                            className="text-indigo-400"
                          >
                            <FileText className="h-3.5 w-3.5" />
                          </a>
                        )}
                        <button
                          onClick={() => void handleDeleteW2(w.id)}
                          className="text-slate-400 hover:text-rose-400"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Form 1040 Returns Table */}
      <div
        data-ai-target="taxes-returns"
        className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <div className="border-b border-slate-200 px-5 py-3.5 text-sm font-semibold dark:border-slate-800">
          Federal Form 1040 Tax Returns
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <th className="px-4 py-3">Year</th>
                <th className="px-4 py-3">Status</th>
                <th className="px-4 py-3 text-right">AGI</th>
                <th className="px-4 py-3 text-right">Taxable</th>
                <th className="px-4 py-3 text-right">Total Tax</th>
                <th className="px-4 py-3 text-right">Eff. Rate</th>
                <th className="px-4 py-3 text-right">Refund / Owed</th>
                <th className="px-4 py-3 text-right">Doc</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
              {!data || data.returns.length === 0 ? (
                <tr>
                  <td colSpan={8} className="px-4 py-8 text-center text-slate-500">
                    No Form 1040 returns logged yet. Drop a tax return PDF into Inbox or click
                    &ldquo;Log Form 1040&rdquo;.
                  </td>
                </tr>
              ) : (
                data.returns.map((r) => (
                  <tr key={r.id}>
                    <td className="px-4 py-3 font-mono-num font-bold">{r.tax_year}</td>
                    <td className="px-4 py-3 capitalize text-slate-400">
                      {r.filing_status.replaceAll('_', ' ')}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num">
                      {formatMoney(r.agi_cents)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num text-slate-400">
                      {formatMoney(r.taxable_income_cents)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num text-rose-400">
                      {formatMoney(r.total_tax_cents)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono-num font-semibold">
                      {formatPct(r.effective_tax_rate_pct)}
                    </td>
                    <td
                      className={`px-4 py-3 text-right font-mono-num font-semibold ${
                        r.refund_cents > 0
                          ? 'text-emerald-400'
                          : r.amount_owed_cents > 0
                            ? 'text-rose-400'
                            : ''
                      }`}
                    >
                      {r.refund_cents > 0
                        ? `+${formatMoney(r.refund_cents)}`
                        : r.amount_owed_cents > 0
                          ? `-${formatMoney(r.amount_owed_cents)}`
                          : '$0.00'}
                    </td>
                    <td className="px-4 py-3 text-right">
                      <div className="inline-flex items-center gap-2">
                        {r.document_id && (
                          <a
                            href={`/api/v1/inbox/${r.document_id}/file`}
                            target="_blank"
                            rel="noreferrer"
                            className="text-indigo-400"
                          >
                            <FileText className="h-3.5 w-3.5" />
                          </a>
                        )}
                        <button
                          onClick={() => void handleDeleteReturn(r.id)}
                          className="text-slate-400 hover:text-rose-400"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Add W-2 Modal */}
      <Modal open={w2Modal} onClose={() => setW2Modal(false)} title="Log W-2 Statement" maxWidth="max-w-xl">
        <form onSubmit={handleCreateW2} className="space-y-4">
          {modalError && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
              {modalError}
            </div>
          )}
          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1 block text-xs text-slate-400">Tax Year</label>
              <IntegerInput
                value={w2Form.tax_year}
                min={1990}
                max={2100}
                onChange={(tax_year) => setW2Form({ ...w2Form, tax_year })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div className="sm:col-span-2">
              <label className="mb-1 block text-xs text-slate-400">Employer *</label>
              <input
                type="text"
                required
                value={w2Form.employer}
                onChange={(e) => setW2Form({ ...w2Form, employer: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            {W2_MONEY_FIELDS.map(([label, key]) => (
              <div key={key}>
                <label className="mb-1 block text-[11px] text-slate-400">{label}</label>
                <MoneyInput
                  valueCents={w2Form[key]}
                  onChangeCents={(cents) => setW2Form({ ...w2Form, [key]: cents })}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                />
              </div>
            ))}
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setW2Modal(false)}
              className="rounded-xl px-4 py-2 text-xs text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={savingW2}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              {savingW2 ? 'Saving...' : 'Save W-2'}
            </button>
          </div>
        </form>
      </Modal>

      {/* Add Form 1040 Modal */}
      <Modal
        open={retModal}
        onClose={() => setRetModal(false)}
        title="Log Federal Form 1040"
        maxWidth="max-w-xl"
      >
        <form onSubmit={handleSaveReturn} className="space-y-4">
          {modalError && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
              {modalError}
            </div>
          )}
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs text-slate-400">Tax Year</label>
              <IntegerInput
                value={retForm.tax_year}
                min={1990}
                max={2100}
                onChange={(tax_year) => setRetForm({ ...retForm, tax_year })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs text-slate-400">Filing Status</label>
              <select
                value={retForm.filing_status}
                onChange={(e) => setRetForm({ ...retForm, filing_status: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              >
                <option value="married_filing_jointly">Married Filing Jointly</option>
                <option value="single">Single</option>
                <option value="married_filing_separately">Married Filing Separately</option>
                <option value="head_of_household">Head of Household</option>
              </select>
            </div>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            {RETURN_MONEY_FIELDS.map(([label, key]) => (
              <div key={key}>
                <label className="mb-1 block text-[11px] text-slate-400">{label}</label>
                <MoneyInput
                  valueCents={retForm[key]}
                  onChangeCents={(cents) => setRetForm({ ...retForm, [key]: cents })}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                />
              </div>
            ))}
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setRetModal(false)}
              className="rounded-xl px-4 py-2 text-xs text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={savingReturn}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              {savingReturn ? 'Saving...' : 'Save Tax Return'}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
