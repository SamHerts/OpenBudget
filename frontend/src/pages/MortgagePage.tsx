import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  ArrowLeftRight,
  Calculator,
  CalendarClock,
  FileText,
  Home,
  Percent,
  PiggyBank,
  Plus,
  Trash2,
  TrendingDown,
  Upload,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import { formatMoney, todayDateKey } from '../lib/format';
import type {
  Account,
  DocumentsViewIntent,
  MortgageOverview,
  PageKey,
  TransactionsFilterIntent,
} from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import { MortgageBreakdownChart } from '../components/charts/NetWorthCharts';
import { Modal } from '../components/Modal';
import { MoneyInput } from '../components/MoneyInput';

interface MortgagePageProps {
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
  onOpenDocuments?: (intent: DocumentsViewIntent) => void;
  onNavigate?: (page: PageKey) => void;
}

interface MortgageFormState {
  account_id: string;
  statement_date: string;
  due_date: string;
  servicer: string;
  loan_number_last_four: string;
  apr_pct: string;
  unpaid_principal_cents: number;
  escrow_balance_cents: number;
  payment_due_cents: number;
  principal_due_cents: number;
  interest_due_cents: number;
  escrow_due_cents: number;
  ytd_principal_cents: number;
  ytd_interest_cents: number;
  ytd_escrow_cents: number;
  notes: string;
}

function createEmptyMortgageForm(): MortgageFormState {
  return {
    account_id: '',
    statement_date: todayDateKey(),
    due_date: '',
    servicer: '',
    loan_number_last_four: '',
    apr_pct: '',
    unpaid_principal_cents: 0,
    escrow_balance_cents: 0,
    payment_due_cents: 0,
    principal_due_cents: 0,
    interest_due_cents: 0,
    escrow_due_cents: 0,
    ytd_principal_cents: 0,
    ytd_interest_cents: 0,
    ytd_escrow_cents: 0,
    notes: '',
  };
}

interface PayoffProjection {
  months: number;
  totalInterestCents: number;
  payoffLabel: string;
}

function simulateAmortization(
  balanceCents: number,
  aprMillipct: number,
  monthlyPiCents: number,
  extraMonthlyCents: number,
  anchorDateIso: string
): PayoffProjection | null {
  if (balanceCents <= 0 || monthlyPiCents <= 0) return null;
  const monthlyRate = aprMillipct / 1000 / 100 / 12;
  const effectivePayment = monthlyPiCents + Math.max(0, extraMonthlyCents);
  if (effectivePayment <= 0) return null;

  // Guard against non-amortizing schedules where monthly interest >= payment
  if (monthlyRate > 0 && balanceCents * monthlyRate >= effectivePayment - 0.5) {
    return null;
  }

  let remaining = balanceCents;
  let totalInterest = 0;
  let months = 0;
  const maxMonths = 600; // 50-year safety cap

  while (remaining > 0.5 && months < maxMonths) {
    const interest = remaining * monthlyRate;
    const principal = Math.min(remaining, effectivePayment - interest);
    if (principal <= 0) return null;
    remaining -= principal;
    totalInterest += interest;
    months += 1;
  }

  const parsedYear = Number.parseInt(anchorDateIso.slice(0, 4), 10);
  const parsedMonth = Number.parseInt(anchorDateIso.slice(5, 7), 10);
  const baseDate =
    Number.isFinite(parsedYear) && Number.isFinite(parsedMonth)
      ? new Date(Date.UTC(parsedYear, parsedMonth - 1, 1))
      : new Date();
  const payoffDate = new Date(
    Date.UTC(baseDate.getUTCFullYear(), baseDate.getUTCMonth() + months, 1)
  );
  const payoffLabel = payoffDate.toLocaleDateString('en-US', {
    month: 'short',
    year: 'numeric',
    timeZone: 'UTC',
  });

  return {
    months,
    totalInterestCents: Math.round(totalInterest),
    payoffLabel,
  };
}

function formatMonthsDuration(totalMonths: number): string {
  const yrs = Math.floor(totalMonths / 12);
  const mos = totalMonths % 12;
  if (yrs === 0) return `${mos} mo${mos === 1 ? '' : 's'}`;
  if (mos === 0) return `${yrs} yr${yrs === 1 ? '' : 's'}`;
  return `${yrs} yr${yrs === 1 ? '' : 's'} ${mos} mo${mos === 1 ? '' : 's'}`;
}

export function MortgagePage({
  onOpenTransactions,
  onOpenDocuments,
  onNavigate,
}: MortgagePageProps) {
  const [overview, setOverview] = useState<MortgageOverview | null>(null);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Selected real-asset account for Home Equity comparison
  const [selectedHomeAssetId, setSelectedHomeAssetId] = useState<string>('');
  // Extra monthly principal for payoff estimator (cents)
  const [extraPrincipalCents, setExtraPrincipalCents] = useState<number>(25_000);

  // Add statement modal
  const [modalOpen, setModalOpen] = useState(false);
  const [form, setForm] = useState<MortgageFormState>(createEmptyMortgageForm);
  const [saving, setSaving] = useState(false);
  const [modalError, setModalError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [m, accts] = await Promise.all([api.listMortgages(), api.listAccounts()]);
      setOverview(m);
      setAccounts(accts);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading mortgage data');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const activeAccounts = useMemo(() => accounts.filter((a) => a.is_archived === 0), [accounts]);
  const mortgageAccounts = useMemo(
    () => activeAccounts.filter((a) => a.account_type === 'mortgage'),
    [activeAccounts]
  );
  const realAssetAccounts = useMemo(
    () => activeAccounts.filter((a) => a.account_type === 'asset'),
    [activeAccounts]
  );

  // Pick a likely Home asset account automatically when real assets exist
  useEffect(() => {
    if (realAssetAccounts.length === 0) {
      setSelectedHomeAssetId('');
      return;
    }
    if (selectedHomeAssetId && realAssetAccounts.some((a) => a.id === selectedHomeAssetId)) {
      return;
    }
    const homeLike = realAssetAccounts.find((a) =>
      /home|house|property|residence|real\s*estate|condo/i.test(a.name)
    );
    setSelectedHomeAssetId(homeLike?.id ?? realAssetAccounts[0].id);
  }, [realAssetAccounts, selectedHomeAssetId]);

  const latest = overview?.latest ?? null;
  const previous =
    overview && overview.statements.length >= 2 ? overview.statements[1] : null;
  const principalDeltaCents =
    latest && previous ? latest.unpaid_principal_cents - previous.unpaid_principal_cents : 0;

  const selectedHomeAsset = useMemo(
    () => realAssetAccounts.find((a) => a.id === selectedHomeAssetId) ?? null,
    [realAssetAccounts, selectedHomeAssetId]
  );

  const equityStats = useMemo(() => {
    if (!latest || !selectedHomeAsset || selectedHomeAsset.current_balance_cents <= 0) {
      return null;
    }
    const homeValue = selectedHomeAsset.current_balance_cents;
    const equityCents = homeValue - latest.unpaid_principal_cents;
    const ltvPct = (latest.unpaid_principal_cents / homeValue) * 100;
    const equityPct = Math.max(0, Math.min(100, (equityCents / homeValue) * 100));
    return { homeValue, equityCents, ltvPct, equityPct };
  }, [latest, selectedHomeAsset]);

  const payoffComparison = useMemo(() => {
    if (!latest) return null;
    const piCents = latest.principal_due_cents + latest.interest_due_cents;
    if (latest.unpaid_principal_cents <= 0 || piCents <= 0) return null;
    const baseline = simulateAmortization(
      latest.unpaid_principal_cents,
      latest.interest_rate_millipct,
      piCents,
      0,
      latest.statement_date
    );
    if (!baseline) return null;
    const accelerated = simulateAmortization(
      latest.unpaid_principal_cents,
      latest.interest_rate_millipct,
      piCents,
      extraPrincipalCents,
      latest.statement_date
    );
    if (!accelerated) return null;
    return {
      piCents,
      baseline,
      accelerated,
      monthsSaved: Math.max(0, baseline.months - accelerated.months),
      interestSavedCents: Math.max(
        0,
        baseline.totalInterestCents - accelerated.totalInterestCents
      ),
    };
  }, [latest, extraPrincipalCents]);

  const openAddModal = () => {
    const base = createEmptyMortgageForm();
    if (latest) {
      base.account_id = latest.account_id ?? mortgageAccounts[0]?.id ?? '';
      base.servicer = latest.servicer;
      base.loan_number_last_four = latest.loan_number_last_four ?? '';
      base.apr_pct =
        latest.interest_rate_millipct > 0
          ? (latest.interest_rate_millipct / 1000).toFixed(3)
          : '';
      base.payment_due_cents = latest.payment_due_cents;
      base.escrow_due_cents = latest.escrow_due_cents;
    } else if (mortgageAccounts[0]) {
      base.account_id = mortgageAccounts[0].id;
      base.servicer = mortgageAccounts[0].institution || mortgageAccounts[0].name;
      base.loan_number_last_four = mortgageAccounts[0].last_four ?? '';
      base.unpaid_principal_cents = mortgageAccounts[0].current_balance_cents;
    }
    setForm(base);
    setModalError(null);
    setModalOpen(true);
  };

  const handleCreateStatement = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!form.servicer.trim()) {
      setModalError('Servicer name is required.');
      return;
    }
    setSaving(true);
    setModalError(null);
    try {
      const aprFloat = Number.parseFloat(form.apr_pct);
      const interestRateMillipct = Number.isFinite(aprFloat) ? Math.round(aprFloat * 1000) : 0;
      const computedTotalDue =
        form.payment_due_cents > 0
          ? form.payment_due_cents
          : form.principal_due_cents + form.interest_due_cents + form.escrow_due_cents;

      await api.createMortgage({
        account_id: form.account_id || null,
        statement_date: form.statement_date,
        due_date: form.due_date || null,
        servicer: form.servicer.trim(),
        loan_number_last_four: form.loan_number_last_four.trim() || null,
        unpaid_principal_cents: form.unpaid_principal_cents,
        escrow_balance_cents: form.escrow_balance_cents,
        interest_rate_millipct: interestRateMillipct,
        payment_due_cents: computedTotalDue,
        principal_due_cents: form.principal_due_cents,
        interest_due_cents: form.interest_due_cents,
        escrow_due_cents: form.escrow_due_cents,
        ytd_principal_cents: form.ytd_principal_cents,
        ytd_interest_cents: form.ytd_interest_cents,
        ytd_escrow_cents: form.ytd_escrow_cents,
        notes: form.notes.trim(),
      });
      setModalOpen(false);
      await load();
    } catch (err) {
      setModalError(err instanceof Error ? err.message : 'Failed saving mortgage statement');
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteStatement = async (id: string) => {
    if (!confirm('Delete this mortgage statement record?')) return;
    setError(null);
    try {
      await api.deleteMortgage(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting mortgage statement');
    }
  };

  const handleOpenLedgerPayments = () => {
    if (!onOpenTransactions) return;
    const servicerTerm = latest?.servicer?.split(/\s+/)[0] || 'mortgage';
    onOpenTransactions({
      search: servicerTerm,
      includeTransfers: true,
      contextTitle: latest ? `${latest.servicer} Mortgage Payments` : 'Mortgage Payments',
      contextSubtitle: `Matching "${servicerTerm}" in transactions ledger`,
      returnTo: 'mortgage',
      returnLabel: 'Back to Mortgage',
    });
  };

  return (
    <div className="space-y-6">
      {/* Page Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Home Mortgage</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Track unpaid principal, monthly Principal/Interest/Escrow split, equity progress, and
            statement history
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {onOpenTransactions && (
            <button
              type="button"
              onClick={handleOpenLedgerPayments}
              className="inline-flex items-center gap-2 rounded-xl border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              <ArrowLeftRight className="h-4 w-4" />
              View Payments in Ledger
            </button>
          )}
          {onNavigate && (
            <button
              type="button"
              onClick={() => onNavigate('documents')}
              className="inline-flex items-center gap-2 rounded-xl border border-indigo-500/40 bg-indigo-500/10 px-3.5 py-2 text-xs font-semibold text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300"
            >
              <Upload className="h-4 w-4" />
              Import Statement PDF
            </button>
          )}
          <button
            type="button"
            onClick={openAddModal}
            className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-4 w-4" />
            Add Statement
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

      {loading ? (
        <div className="flex min-h-[240px] items-center justify-center text-slate-400">
          <div className="h-7 w-7 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
        </div>
      ) : !latest ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-10 text-center dark:border-slate-800 dark:bg-slate-900/60">
          <div className="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-2xl bg-amber-500/15 text-amber-400">
            <Home className="h-6 w-6" />
          </div>
          <h2 className="text-base font-semibold">No Mortgage Statements Recorded Yet</h2>
          <p className="mx-auto mt-1.5 max-w-md text-xs text-slate-500 dark:text-slate-400">
            Drop a monthly mortgage statement PDF into <strong>Inbox &amp; Staging</strong> to parse
            principal, interest, escrow, and APR automatically, or log one manually.
          </p>
          <div className="mt-5 flex flex-wrap justify-center gap-2">
            {onNavigate && (
              <button
                type="button"
                onClick={() => onNavigate('documents')}
                className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
              >
                <Upload className="h-4 w-4" />
                Go to Inbox &amp; Staging
              </button>
            )}
            <button
              type="button"
              onClick={openAddModal}
              className="inline-flex items-center gap-2 rounded-xl border border-slate-300 px-4 py-2 text-xs font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
            >
              <Plus className="h-4 w-4" />
              Add Statement Manually
            </button>
          </div>
        </div>
      ) : (
        <>
          {/* Servicer Identity Banner */}
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200/80 bg-white px-5 py-3.5 dark:border-slate-800/80 dark:bg-slate-900/80">
            <div className="flex items-center gap-3">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-amber-500/15 text-amber-400">
                <Home className="h-5 w-5" />
              </div>
              <div>
                <div className="text-sm font-semibold">
                  {latest.servicer} Mortgage
                  {latest.loan_number_last_four && (
                    <span className="ml-1.5 font-mono-num text-xs text-slate-500">
                      (••{latest.loan_number_last_four})
                    </span>
                  )}
                </div>
                <div className="text-xs text-slate-500">
                  Latest Statement: {latest.statement_date}
                  {latest.due_date ? ` • Next Due ${latest.due_date}` : ''} •{' '}
                  {(latest.interest_rate_millipct / 1000).toFixed(3)}% APR
                </div>
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-4 text-xs">
              <div>
                <span className="text-slate-500">YTD Principal:</span>{' '}
                <strong className="font-mono-num text-emerald-400">
                  {formatMoney(latest.ytd_principal_cents)}
                </strong>
              </div>
              <div>
                <span className="text-slate-500">YTD Interest:</span>{' '}
                <strong className="font-mono-num text-amber-400">
                  {formatMoney(latest.ytd_interest_cents)}
                </strong>
              </div>
              <div>
                <span className="text-slate-500">YTD Escrow:</span>{' '}
                <strong className="font-mono-num text-sky-400">
                  {formatMoney(latest.ytd_escrow_cents)}
                </strong>
              </div>
              {latest.document_id && onOpenDocuments && (
                <button
                  type="button"
                  onClick={() =>
                    onOpenDocuments({
                      documentKind: 'mortgage',
                      documentId: latest.document_id!,
                    })
                  }
                  className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-1 text-[11px] font-semibold text-indigo-400 hover:bg-indigo-500/20"
                >
                  <FileText className="h-3.5 w-3.5" />
                  Latest PDF
                </button>
              )}
            </div>
          </div>

          {/* KPI Row */}
          <div data-ai-target="mortgage-kpis" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
            <KpiCard
              label="Unpaid Principal Balance"
              value={formatMoney(latest.unpaid_principal_cents)}
              trend={
                previous
                  ? {
                      label: `${formatMoney(principalDeltaCents, { showSign: true, compact: true })} vs prev`,
                      tone:
                        principalDeltaCents < 0
                          ? 'positive'
                          : principalDeltaCents > 0
                            ? 'negative'
                            : 'neutral',
                    }
                  : undefined
              }
              subtext={`${(latest.interest_rate_millipct / 1000).toFixed(3)}% APR`}
              icon={<TrendingDown className="h-4 w-4" />}
              accent="rose"
            />
            <KpiCard
              label="Monthly Payment Due"
              value={formatMoney(latest.payment_due_cents)}
              subtext={`P&I ${formatMoney(latest.principal_due_cents + latest.interest_due_cents)} • Escrow ${formatMoney(latest.escrow_due_cents)}`}
              icon={<CalendarClock className="h-4 w-4" />}
              accent="indigo"
            />
            <KpiCard
              label="Monthly Equity Share"
              value={`${(overview?.principal_share_pct ?? 0).toFixed(1)}%`}
              subtext={`Principal ${formatMoney(latest.principal_due_cents)} / Interest ${formatMoney(latest.interest_due_cents)}`}
              icon={<Percent className="h-4 w-4" />}
              accent="emerald"
            />
            <KpiCard
              label="Escrow Balance"
              value={formatMoney(latest.escrow_balance_cents)}
              subtext={`Monthly escrow ${formatMoney(latest.escrow_due_cents)} • YTD ${formatMoney(latest.ytd_escrow_cents)}`}
              icon={<PiggyBank className="h-4 w-4" />}
              accent="amber"
            />
          </div>

          {/* Estimated Home Equity Bar (when a Real Asset / Home account exists) */}
          {equityStats && selectedHomeAsset && (
            <div
              data-ai-target="mortgage-equity"
              className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
            >
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">Estimated Home Equity</h2>
                  <p className="text-xs text-slate-500">
                    Comparing property asset value against current unpaid mortgage principal
                  </p>
                </div>
                {realAssetAccounts.length > 1 && (
                  <select
                    value={selectedHomeAssetId}
                    onChange={(e) => setSelectedHomeAssetId(e.target.value)}
                    className="rounded-xl border border-slate-300 bg-white px-3 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
                  >
                    {realAssetAccounts.map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.name} ({formatMoney(a.current_balance_cents)})
                      </option>
                    ))}
                  </select>
                )}
              </div>

              <div className="mb-3 grid gap-3 text-xs sm:grid-cols-4">
                <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                  <div className="text-slate-500">{selectedHomeAsset.name}</div>
                  <div className="mt-1 font-mono-num text-sm font-bold">
                    {formatMoney(equityStats.homeValue)}
                  </div>
                </div>
                <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                  <div className="text-slate-500">Remaining Principal</div>
                  <div className="mt-1 font-mono-num text-sm font-bold text-rose-400">
                    {formatMoney(latest.unpaid_principal_cents)}
                  </div>
                </div>
                <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                  <div className="text-slate-500">Estimated Equity</div>
                  <div
                    className={`mt-1 font-mono-num text-sm font-bold ${
                      equityStats.equityCents >= 0 ? 'text-emerald-400' : 'text-rose-400'
                    }`}
                  >
                    {formatMoney(equityStats.equityCents)}
                  </div>
                </div>
                <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                  <div className="text-slate-500">Loan-to-Value (LTV)</div>
                  <div className="mt-1 font-mono-num text-sm font-bold text-indigo-400">
                    {equityStats.ltvPct.toFixed(1)}%
                  </div>
                </div>
              </div>

              <div className="h-3 w-full overflow-hidden rounded-full bg-rose-500/20">
                <div
                  className="h-full rounded-full bg-emerald-500 transition-all"
                  style={{ width: `${equityStats.equityPct.toFixed(1)}%` }}
                />
              </div>
              <div className="mt-1.5 flex justify-between text-[11px] text-slate-500">
                <span>Equity: {equityStats.equityPct.toFixed(1)}%</span>
                <span>Loan Remaining: {(100 - equityStats.equityPct).toFixed(1)}%</span>
              </div>
            </div>
          )}

          {/* Chart + Extra Principal Payoff Estimator */}
          <div className="grid gap-6 lg:grid-cols-12">
            <div
              data-ai-target="mortgage-chart"
              className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-7"
            >
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">
                    Payment Split — Principal vs. Interest &amp; Escrow
                  </h2>
                  <p className="text-xs text-slate-500">
                    Monthly breakdown across your latest recorded statements
                  </p>
                </div>
                <span className="text-[11px] text-slate-500">
                  {overview?.statements.length ?? 0} statement
                  {(overview?.statements.length ?? 0) === 1 ? '' : 's'}
                </span>
              </div>
              <MortgageBreakdownChart statements={overview?.statements ?? []} />
            </div>

            <div
              data-ai-target="mortgage-calculator"
              className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-5"
            >
              <div className="mb-3 flex items-center gap-2">
                <Calculator className="h-4 w-4 text-indigo-400" />
                <div>
                  <h2 className="text-base font-semibold">Extra Principal Estimator</h2>
                  <p className="text-xs text-slate-500">
                    Simulate recurring extra principal payments on your current balance
                  </p>
                </div>
              </div>

              {payoffComparison ? (
                <div className="space-y-4">
                  <div>
                    <label className="mb-1.5 block text-[11px] font-medium text-slate-500">
                      Extra Monthly Principal ($)
                    </label>
                    <div className="flex flex-wrap items-center gap-2">
                      <MoneyInput
                        valueCents={extraPrincipalCents}
                        onChangeCents={setExtraPrincipalCents}
                        aria-label="Extra monthly principal"
                        className="w-32 rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
                      />
                      {[0, 10_000, 25_000, 50_000, 100_000].map((preset) => (
                        <button
                          key={preset}
                          type="button"
                          onClick={() => setExtraPrincipalCents(preset)}
                          className={`rounded-lg px-2 py-1 text-[11px] font-semibold transition ${
                            extraPrincipalCents === preset
                              ? 'bg-indigo-600 text-white'
                              : 'border border-slate-200 text-slate-500 hover:bg-slate-100 dark:border-slate-800 dark:hover:bg-slate-800'
                          }`}
                        >
                          +{formatMoney(preset, { compact: true })}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="grid grid-cols-2 gap-3 text-xs">
                    <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                      <div className="text-slate-500">Current Schedule</div>
                      <div className="mt-1 font-mono-num text-sm font-bold">
                        {payoffComparison.baseline.payoffLabel}
                      </div>
                      <div className="mt-0.5 text-[11px] text-slate-500">
                        {formatMonthsDuration(payoffComparison.baseline.months)} left
                      </div>
                      <div className="mt-1 text-[11px] text-slate-500">
                        Remaining Interest: {formatMoney(payoffComparison.baseline.totalInterestCents, { compact: true })}
                      </div>
                    </div>

                    <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-3">
                      <div className="text-emerald-600 dark:text-emerald-300">
                        With +{formatMoney(extraPrincipalCents)}/mo
                      </div>
                      <div className="mt-1 font-mono-num text-sm font-bold text-emerald-500 dark:text-emerald-300">
                        {payoffComparison.accelerated.payoffLabel}
                      </div>
                      <div className="mt-0.5 text-[11px] text-emerald-600/80 dark:text-emerald-300/80">
                        Saves{' '}
                        {payoffComparison.monthsSaved > 0
                          ? formatMonthsDuration(payoffComparison.monthsSaved)
                          : '0 mos'}
                      </div>
                      <div className="mt-1 text-[11px] font-semibold text-emerald-500 dark:text-emerald-300">
                        Interest saved: {formatMoney(payoffComparison.interestSavedCents)}
                      </div>
                    </div>
                  </div>

                  <p className="text-[11px] text-slate-500">
                    Based on {formatMoney(latest.unpaid_principal_cents)} balance at{' '}
                    {(latest.interest_rate_millipct / 1000).toFixed(3)}% APR and{' '}
                    {formatMoney(payoffComparison.piCents)}/mo base P&amp;I.
                  </p>
                </div>
              ) : (
                <p className="py-8 text-center text-xs text-slate-500">
                  Add APR and Principal/Interest payment amounts on your latest statement to run
                  payoff projections.
                </p>
              )}
            </div>
          </div>

          {/* Statement & Payment History Table */}
          <div
            data-ai-target="mortgage-history"
            className="rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
          >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 px-5 py-4 dark:border-slate-800">
              <div>
                <h2 className="text-base font-semibold">Statement &amp; Payment History</h2>
                <p className="text-xs text-slate-500">
                  All recorded mortgage statements ordered newest first
                </p>
              </div>
              <span className="text-xs text-slate-500">
                {overview?.statements.length ?? 0} record
                {(overview?.statements.length ?? 0) === 1 ? '' : 's'}
              </span>
            </div>

            <div className="overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
                  <tr>
                    <th className="px-4 py-3">Statement</th>
                    <th className="px-4 py-3">Servicer</th>
                    <th className="px-4 py-3 text-right">Unpaid Principal</th>
                    <th className="px-4 py-3 text-right">Payment</th>
                    <th className="px-4 py-3 text-right">Principal</th>
                    <th className="px-4 py-3 text-right">Interest</th>
                    <th className="px-4 py-3 text-right">Escrow</th>
                    <th className="px-4 py-3 text-right">APR</th>
                    <th className="px-4 py-3 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
                  {(overview?.statements ?? []).map((stmt) => (
                    <tr
                      key={stmt.id}
                      className="transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
                    >
                      <td className="px-4 py-3 whitespace-nowrap">
                        <div className="font-mono-num font-medium">{stmt.statement_date}</div>
                        {stmt.due_date && (
                          <div className="text-[11px] text-slate-500">Due {stmt.due_date}</div>
                        )}
                      </td>
                      <td className="px-4 py-3">
                        <div className="font-medium">{stmt.servicer}</div>
                        {stmt.loan_number_last_four && (
                          <div className="font-mono-num text-[11px] text-slate-500">
                            ••{stmt.loan_number_last_four}
                          </div>
                        )}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num font-semibold text-rose-400">
                        {formatMoney(stmt.unpaid_principal_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num font-semibold">
                        {formatMoney(stmt.payment_due_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-emerald-400">
                        {formatMoney(stmt.principal_due_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-amber-400">
                        {formatMoney(stmt.interest_due_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-slate-400">
                        {formatMoney(stmt.escrow_due_cents)}
                      </td>
                      <td className="px-4 py-3 text-right font-mono-num text-slate-400">
                        {stmt.interest_rate_millipct > 0
                          ? `${(stmt.interest_rate_millipct / 1000).toFixed(3)}%`
                          : '—'}
                      </td>
                      <td className="px-4 py-3 text-right">
                        <div className="inline-flex items-center gap-1.5">
                          {stmt.document_id &&
                            (onOpenDocuments ? (
                              <button
                                type="button"
                                onClick={() =>
                                  onOpenDocuments({
                                    documentKind: 'mortgage',
                                    documentId: stmt.document_id!,
                                  })
                                }
                                title="Inspect source document"
                                className="rounded-lg p-1.5 text-slate-400 hover:bg-indigo-500/10 hover:text-indigo-400"
                              >
                                <FileText className="h-3.5 w-3.5" />
                              </button>
                            ) : (
                              <a
                                href={`/api/v1/inbox/${stmt.document_id}/file`}
                                target="_blank"
                                rel="noreferrer"
                                title="Open source PDF"
                                className="rounded-lg p-1.5 text-slate-400 hover:bg-indigo-500/10 hover:text-indigo-400"
                              >
                                <FileText className="h-3.5 w-3.5" />
                              </a>
                            ))}
                          <button
                            type="button"
                            onClick={() => void handleDeleteStatement(stmt.id)}
                            title="Delete statement"
                            className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </>
      )}

      {/* Add Mortgage Statement Modal */}
      <Modal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        title="Add Mortgage Statement"
        subtitle="Record monthly principal, interest, escrow, and balance details manually."
        maxWidth="max-w-2xl"
      >
        <form onSubmit={handleCreateStatement} className="space-y-4">
          {modalError && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
              {modalError}
            </div>
          )}

          <div className="grid gap-3 sm:grid-cols-3">
            <div className="sm:col-span-2">
              <label className="mb-1 block text-xs font-medium text-slate-400">Servicer *</label>
              <input
                type="text"
                required
                placeholder="Pennymac, Rocket Mortgage, Chase..."
                value={form.servicer}
                onChange={(e) => setForm({ ...form, servicer: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Loan Last 4
              </label>
              <input
                type="text"
                maxLength={4}
                placeholder="1234"
                value={form.loan_number_last_four}
                onChange={(e) => setForm({ ...form, loan_number_last_four: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Statement Date *
              </label>
              <input
                type="date"
                required
                value={form.statement_date}
                onChange={(e) => setForm({ ...form, statement_date: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">Due Date</label>
              <input
                type="date"
                value={form.due_date}
                onChange={(e) => setForm({ ...form, due_date: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">APR (%)</label>
              <input
                type="number"
                step="0.001"
                min="0"
                max="30"
                placeholder="5.990"
                value={form.apr_pct}
                onChange={(e) => setForm({ ...form, apr_pct: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Unpaid Principal ($) *
              </label>
              <MoneyInput
                valueCents={form.unpaid_principal_cents}
                onChangeCents={(v) => setForm({ ...form, unpaid_principal_cents: v })}
                placeholder="325000.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Escrow Balance ($)
              </label>
              <MoneyInput
                valueCents={form.escrow_balance_cents}
                onChangeCents={(v) => setForm({ ...form, escrow_balance_cents: v })}
                placeholder="3500.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Linked Account
              </label>
              <select
                value={form.account_id}
                onChange={(e) => setForm({ ...form, account_id: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              >
                <option value="">None</option>
                {activeAccounts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-4">
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Total Payment ($)
              </label>
              <MoneyInput
                valueCents={form.payment_due_cents}
                onChangeCents={(v) => setForm({ ...form, payment_due_cents: v })}
                placeholder="2450.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Principal ($)
              </label>
              <MoneyInput
                valueCents={form.principal_due_cents}
                onChangeCents={(v) => setForm({ ...form, principal_due_cents: v })}
                placeholder="480.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Interest ($)
              </label>
              <MoneyInput
                valueCents={form.interest_due_cents}
                onChangeCents={(v) => setForm({ ...form, interest_due_cents: v })}
                placeholder="1520.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">Escrow ($)</label>
              <MoneyInput
                valueCents={form.escrow_due_cents}
                onChangeCents={(v) => setForm({ ...form, escrow_due_cents: v })}
                placeholder="450.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                YTD Principal ($)
              </label>
              <MoneyInput
                valueCents={form.ytd_principal_cents}
                onChangeCents={(v) => setForm({ ...form, ytd_principal_cents: v })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                YTD Interest ($)
              </label>
              <MoneyInput
                valueCents={form.ytd_interest_cents}
                onChangeCents={(v) => setForm({ ...form, ytd_interest_cents: v })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                YTD Escrow ($)
              </label>
              <MoneyInput
                valueCents={form.ytd_escrow_cents}
                onChangeCents={(v) => setForm({ ...form, ytd_escrow_cents: v })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">Notes</label>
            <input
              type="text"
              placeholder="Optional note (e.g. extra principal payment, escrow adjustment)"
              value={form.notes}
              onChange={(e) => setForm({ ...form, notes: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setModalOpen(false)}
              className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={saving}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              {saving ? 'Saving...' : 'Save Statement'}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
