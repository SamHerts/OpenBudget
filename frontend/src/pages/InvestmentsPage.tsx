import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Briefcase,
  Coins,
  FileText,
  PieChart as PieChartIcon,
  PiggyBank,
  Plus,
  RefreshCw,
  ShieldCheck,
  Trash2,
  TrendingUp,
  Upload,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import { formatMoney, formatPct, todayDateKey } from '../lib/format';
import type {
  AggregatedHolding,
  AllocationBucket,
  DocumentsViewIntent,
  InvestmentAccountSummary,
  InvestmentHoldingView,
  InvestmentsOverviewResponse,
  InvestmentsViewIntent,
  PageKey,
  AccountReturn,
  ProjectionSettingsPayload,
} from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import {
  AllocationDonutChart,
  PerformanceAttributionChart,
  PortfolioHistoryChart,
  type PortfolioHistoryMode,
} from '../components/charts/InvestmentCharts';
import { HoldingsBreakdownCard } from '../components/investments/HoldingsBreakdownCard';
import { ReturnsCard } from '../components/investments/ReturnsCard';
import { RetirementProjectionSection } from '../components/investments/RetirementProjectionSection';
import {
  HoldingModal,
  holdingToForm,
  InvestmentStatementModal,
  type HoldingFormState,
  type StatementFormState,
} from '../components/investments/InvestmentModals';

interface InvestmentsPageProps {
  viewIntent?: InvestmentsViewIntent | null;
  intentVersion?: number;
  onOpenDocuments?: (intent: DocumentsViewIntent) => void;
  onNavigate?: (page: PageKey) => void;
}

type AccountScope = 'all' | 'retirement' | 'brokerage' | string;

const TAX_BUCKET_STYLE: Record<string, string> = {
  tax_free_roth: 'bg-emerald-500/15 text-emerald-400',
  tax_deferred: 'bg-indigo-500/15 text-indigo-400',
  taxable: 'bg-sky-500/15 text-sky-400',
  hsa: 'bg-amber-500/15 text-amber-400',
};

const ACCOUNT_DONUT_COLORS = ['#10b981', '#6366f1', '#0ea5e9', '#f59e0b', '#a855f7', '#ec4899'];

function createEmptyHoldingForm(defaultAccountId: string): HoldingFormState {
  return {
    id: null,
    account_id: defaultAccountId,
    as_of_date: todayDateKey(),
    symbol: '',
    name: '',
    asset_class: 'us_equity',
    quantity: '0',
    price_cents: 0,
    market_value_cents: 0,
    has_cost_basis: false,
    cost_basis_cents: 0,
    has_income: false,
    est_annual_income_cents: 0,
    notes: '',
  };
}

function createEmptyStatementForm(defaultAccountId: string): StatementFormState {
  return {
    account_id: defaultAccountId,
    statement_date: todayDateKey(),
    period_start: '',
    beginning_balance_cents: 0,
    ending_balance_cents: 0,
    cash_balance_cents: 0,
    employee_contributions_cents: 0,
    employer_contributions_cents: 0,
    ytd_employee_contributions_cents: 0,
    ytd_employer_contributions_cents: 0,
    dividends_cents: 0,
    ytd_dividends_cents: 0,
    fees_cents: 0,
    gain_loss_cents: 0,
    ytd_gain_loss_cents: 0,
    has_vested: false,
    vested_balance_cents: 0,
    update_balance_snapshot: true,
    notes: '',
  };
}

export function InvestmentsPage({
  viewIntent,
  intentVersion = 0,
  onOpenDocuments,
  onNavigate,
}: InvestmentsPageProps) {
  const [overview, setOverview] = useState<InvestmentsOverviewResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [banner, setBanner] = useState<string | null>(null);

  const [scope, setScope] = useState<AccountScope>(() => viewIntent?.accountId ?? 'all');
  const [historyMode, setHistoryMode] = useState<PortfolioHistoryMode>('by_type');
  const [historyRange, setHistoryRange] = useState<'6m' | '1y' | '2y' | 'all'>('all');
  const [rightDonutMode, setRightDonutMode] = useState<'tax' | 'account'>('tax');
  const [assetClassFilter, setAssetClassFilter] = useState<string | null>(null);

  // Modals
  const [holdingModalOpen, setHoldingModalOpen] = useState(false);
  const [holdingForm, setHoldingForm] = useState<HoldingFormState>(() =>
    createEmptyHoldingForm('')
  );
  const [savingHolding, setSavingHolding] = useState(false);
  const [holdingModalErr, setHoldingModalErr] = useState<string | null>(null);

  const [stmtModalOpen, setStmtModalOpen] = useState(false);
  const [stmtForm, setStmtForm] = useState<StatementFormState>(() =>
    createEmptyStatementForm('')
  );
  const [savingStmt, setSavingStmt] = useState(false);
  const [stmtModalErr, setStmtModalErr] = useState<string | null>(null);

  useEffect(() => {
    if (viewIntent?.accountId) {
      setScope(viewIntent.accountId);
    }
  }, [intentVersion, viewIntent]);

  // Year-to-date growth net of deposits and withdrawals, per account (replaces the
  // statement-reported figure, which counts deposits a statement doesn't list as gains).
  const [ytdReturns, setYtdReturns] = useState<Record<string, AccountReturn>>({});

  const load = useCallback(async () => {
    try {
      const [data, ytd] = await Promise.all([
        api.investmentsOverview(),
        api.investmentReturns('ytd').catch(() => null),
      ]);
      setOverview(data);
      setYtdReturns(Object.fromEntries((ytd?.accounts ?? []).map((r) => [r.account_id, r])));
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading investments data');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const accounts = useMemo(() => overview?.accounts ?? [], [overview]);
  const rawAccounts = useMemo(() => accounts.map((a) => a.account), [accounts]);

  const selectedAccountId = useMemo(() => {
    if (scope === 'all' || scope === 'retirement' || scope === 'brokerage') return null;
    return accounts.some((a) => a.account.id === scope) ? scope : null;
  }, [scope, accounts]);

  const scopedAccounts = useMemo(() => {
    if (scope === 'all') return accounts;
    if (scope === 'retirement') {
      return accounts.filter(
        (a) => a.account.account_type === 'retirement' || a.account.account_type === 'hsa'
      );
    }
    if (scope === 'brokerage') {
      return accounts.filter((a) => a.account.account_type === 'investment');
    }
    return accounts.filter((a) => a.account.id === scope);
  }, [accounts, scope]);

  const scopedAccountIds = useMemo(
    () => new Set(scopedAccounts.map((a) => a.account.id)),
    [scopedAccounts]
  );

  // Scoped KPI summary so filtering to Retirement / Brokerage / Single Account updates every KPI cleanly
  const scopedKpis = useMemo(() => {
    if (!overview) return null;
    if (scope === 'all') return overview.summary;

    const total = scopedAccounts.reduce((s, a) => s + a.account.current_balance_cents, 0);
    const brok = scopedAccounts
      .filter((a) => a.account.account_type === 'investment')
      .reduce((s, a) => s + a.account.current_balance_cents, 0);
    const ret = scopedAccounts
      .filter((a) => a.account.account_type === 'retirement')
      .reduce((s, a) => s + a.account.current_balance_cents, 0);
    const hsa = scopedAccounts
      .filter((a) => a.account.account_type === 'hsa')
      .reduce((s, a) => s + a.account.current_balance_cents, 0);
    const vested = scopedAccounts.reduce(
      (s, a) => s + (a.vested_balance_cents ?? a.account.current_balance_cents),
      0
    );
    const cb = scopedAccounts.reduce((s, a) => s + (a.cost_basis_cents ?? 0), 0);
    const ug = scopedAccounts.reduce((s, a) => s + (a.unrealized_gain_cents ?? 0), 0);
    const ytdEmp = scopedAccounts.reduce((s, a) => s + a.ytd_employee_contributions_cents, 0);
    const ytdEr = scopedAccounts.reduce((s, a) => s + a.ytd_employer_contributions_cents, 0);
    const ytdDiv = scopedAccounts.reduce((s, a) => s + a.ytd_dividends_cents, 0);
    const ytdGain = scopedAccounts.reduce((s, a) => s + a.ytd_gain_loss_cents, 0);
    const estInc = scopedAccounts.reduce((s, a) => s + a.est_annual_income_cents, 0);

    let periodBegin = 0;
    let periodFlows = 0;
    let periodGain = 0;
    let periodChange = 0;
    for (const a of scopedAccounts) {
      const ls = a.latest_statement;
      if (ls && ls.beginning_balance_cents > 0) {
        periodBegin += ls.beginning_balance_cents;
        periodFlows += ls.net_transfers_cents;
        periodGain += ls.gain_loss_cents;
        periodChange += ls.ending_balance_cents - ls.beginning_balance_cents;
      }
    }
    const avgCap = periodBegin + 0.5 * periodFlows;
    const periodRet = periodBegin > 0 && avgCap > 100 ? (periodGain / avgCap) * 100 : null;

    return {
      ...overview.summary,
      total_value_cents: total,
      brokerage_value_cents: brok,
      retirement_value_cents: ret,
      hsa_value_cents: hsa,
      total_vested_cents: vested,
      unvested_cents: Math.max(0, total - vested),
      total_cost_basis_cents: cb,
      total_unrealized_gain_cents: ug,
      total_unrealized_gain_pct: cb > 0 ? (ug / cb) * 100 : null,
      ytd_employee_contributions_cents: ytdEmp,
      ytd_employer_contributions_cents: ytdEr,
      ytd_dividends_cents: ytdDiv,
      ytd_gain_loss_cents: ytdGain,
      est_annual_dividend_income_cents: estInc,
      portfolio_yield_pct: estInc > 0 && total > 0 ? (estInc / total) * 100 : null,
      latest_period_change_cents: periodChange,
      latest_period_return_pct: periodRet,
    };
  }, [overview, scope, scopedAccounts]);

  const scopedStatements = useMemo(() => {
    const all = overview?.statements ?? [];
    if (scope === 'all') return all;
    return all.filter((s) => scopedAccountIds.has(s.account_id));
  }, [overview, scope, scopedAccountIds]);

  const scopedHoldings = useMemo(() => {
    const all = overview?.holdings ?? [];
    if (scope === 'all') return all;
    return all.filter((h) => scopedAccountIds.has(h.account_id));
  }, [overview, scope, scopedAccountIds]);

  const scopedAggregatedHoldings: AggregatedHolding[] = useMemo(() => {
    if (!overview) return [];
    if (scope === 'all') return overview.aggregated_holdings;
    const bySym = new Map<string, InvestmentHoldingView[]>();
    for (const h of scopedHoldings) {
      const sym = h.symbol.toUpperCase();
      const arr = bySym.get(sym) ?? [];
      arr.push(h);
      bySym.set(sym, arr);
    }
    const totalMv = scopedHoldings.reduce((s, h) => s + h.market_value_cents, 0) || 1;
    return Array.from(bySym.entries())
      .map(([symbol, rows]) => {
        const totalQty = rows.reduce((s, r) => s + r.quantity, 0);
        const mv = rows.reduce((s, r) => s + r.market_value_cents, 0);
        const allHaveCb = rows.every((r) => r.cost_basis_cents !== null);
        const cb = allHaveCb ? rows.reduce((s, r) => s + (r.cost_basis_cents ?? 0), 0) : null;
        const ug = allHaveCb
          ? rows.reduce(
              (s, r) => s + (r.unrealized_gain_cents ?? r.market_value_cents - (r.cost_basis_cents ?? 0)),
              0
            )
          : null;
        const inc = rows.reduce((s, r) => s + (r.est_annual_income_cents ?? 0), 0);
        const best = rows.reduce((a, b) => (b.name.length > a.name.length ? b : a), rows[0]);
        return {
          symbol,
          name: best.name,
          asset_class: best.asset_class,
          asset_class_label: best.asset_class_label,
          total_quantity: totalQty,
          weighted_price_cents: totalQty > 0.00001 ? Math.round(mv / totalQty) : best.price_cents,
          total_market_value_cents: mv,
          total_cost_basis_cents: cb,
          total_unrealized_gain_cents: ug,
          unrealized_gain_pct: cb && cb > 0 && ug !== null ? (ug / cb) * 100 : null,
          total_est_annual_income_cents: inc,
          effective_yield_pct: inc > 0 && mv > 0 ? (inc / mv) * 100 : null,
          portfolio_weight_pct: (mv / totalMv) * 100,
          accounts: rows.map((r) => ({
            account_id: r.account_id,
            account_name: r.account_name,
            tax_bucket: r.tax_bucket,
            quantity: r.quantity,
            market_value_cents: r.market_value_cents,
          })),
        };
      })
      .sort((a, b) => b.total_market_value_cents - a.total_market_value_cents);
  }, [overview, scope, scopedHoldings]);

  const scopedHistory = useMemo(() => {
    const all = overview?.performance_history ?? [];
    const sliced =
      historyRange === '6m'
        ? all.slice(-6)
        : historyRange === '1y'
          ? all.slice(-12)
          : historyRange === '2y'
            ? all.slice(-24)
            : all;

    if (scope === 'all') return sliced;
    return sliced.map((p) => {
      let brok = 0;
      let ret = 0;
      let hsa = 0;
      const byAcct: Record<string, number> = {};
      for (const a of scopedAccounts) {
        const val = p.by_account[a.account.id] ?? 0;
        byAcct[a.account.id] = val;
        if (a.account.account_type === 'investment') brok += val;
        else if (a.account.account_type === 'retirement') ret += val;
        else if (a.account.account_type === 'hsa') hsa += val;
      }
      return {
        ...p,
        brokerage_cents: brok,
        retirement_cents: ret,
        hsa_cents: hsa,
        total_value_cents: brok + ret + hsa,
        by_account: byAcct,
      };
    });
  }, [overview, historyRange, scope, scopedAccounts]);

  // Scoped asset allocation (recompute when filtered to a subset of accounts)
  const scopedAssetAllocation: AllocationBucket[] = useMemo(() => {
    if (!overview) return [];
    if (scope === 'all') return overview.asset_allocation;

    const palette: Record<string, [string, string]> = {
      us_equity: ['US Equities', '#6366f1'],
      intl_equity: ['International Equities', '#0ea5e9'],
      fixed_income: ['Fixed Income / Bonds', '#10b981'],
      real_estate: ['Real Estate (REITs)', '#f59e0b'],
      commodities: ['Commodities & Gold', '#eab308'],
      cash: ['Cash & Stable Value', '#14b8a6'],
      unitemized: ['Unitemized Accounts', '#64748b'],
      other: ['Other', '#a855f7'],
    };

    const totals = new Map<string, { val: number; cnt: number }>();
    for (const h of scopedHoldings) {
      if (h.market_value_cents <= 0) continue;
      const cur = totals.get(h.asset_class) ?? { val: 0, cnt: 0 };
      cur.val += h.market_value_cents;
      cur.cnt += 1;
      totals.set(h.asset_class, cur);
    }
    for (const a of scopedAccounts) {
      if (a.holdings_count === 0 && a.account.current_balance_cents > 0) {
        const cur = totals.get('unitemized') ?? { val: 0, cnt: 0 };
        cur.val += a.account.current_balance_cents;
        cur.cnt += 1;
        totals.set('unitemized', cur);
      } else if (a.cash_balance_cents > 0) {
        const hasCashH = scopedHoldings.some(
          (h) => h.account_id === a.account.id && h.asset_class === 'cash'
        );
        if (!hasCashH) {
          const cur = totals.get('cash') ?? { val: 0, cnt: 0 };
          cur.val += a.cash_balance_cents;
          cur.cnt += 1;
          totals.set('cash', cur);
        }
      }
    }

    const sum = Array.from(totals.values()).reduce((s, e) => s + e.val, 0);
    return Array.from(totals.entries())
      .map(([key, { val, cnt }]) => {
        const [label, color] = palette[key] ?? ['Other', '#a855f7'];
        return {
          key,
          label,
          color,
          value_cents: val,
          pct: sum > 0 ? (val / sum) * 100 : 0,
          count: cnt,
        };
      })
      .sort((a, b) => b.value_cents - a.value_cents);
  }, [overview, scope, scopedHoldings, scopedAccounts]);

  const accountDonutBuckets: AllocationBucket[] = useMemo(() => {
    const positive = scopedAccounts.filter((a) => a.account.current_balance_cents > 0);
    const total = positive.reduce((s, a) => s + a.account.current_balance_cents, 0);
    return positive.map((a, idx) => ({
      key: a.account.id,
      label: a.account.name,
      color: ACCOUNT_DONUT_COLORS[idx % ACCOUNT_DONUT_COLORS.length],
      value_cents: a.account.current_balance_cents,
      pct: total > 0 ? (a.account.current_balance_cents / total) * 100 : 0,
      count: a.holdings_count,
    }));
  }, [scopedAccounts]);

  const scopedTaxBuckets: AllocationBucket[] = useMemo(() => {
    if (!overview) return [];
    if (scope === 'all') return overview.tax_bucket_allocation;
    const total = scopedAccounts.reduce(
      (s, a) => s + Math.max(0, a.account.current_balance_cents),
      0
    );
    const meta: Record<string, [string, string]> = {
      tax_free_roth: ['Tax-Free (Roth)', '#10b981'],
      tax_deferred: ['Tax-Deferred (401k / Trad IRA)', '#6366f1'],
      taxable: ['Taxable Brokerage', '#0ea5e9'],
      hsa: ['HSA (Triple Tax-Advantaged)', '#f59e0b'],
    };
    const map = new Map<string, { val: number; cnt: number }>();
    for (const a of scopedAccounts) {
      if (a.account.current_balance_cents <= 0) continue;
      const cur = map.get(a.tax_bucket) ?? { val: 0, cnt: 0 };
      cur.val += a.account.current_balance_cents;
      cur.cnt += 1;
      map.set(a.tax_bucket, cur);
    }
    return Array.from(map.entries())
      .map(([k, { val, cnt }]) => {
        const [label, color] = meta[k] ?? ['Other', '#94a3b8'];
        return {
          key: k,
          label,
          color,
          value_cents: val,
          pct: total > 0 ? (val / total) * 100 : 0,
          count: cnt,
        };
      })
      .sort((a, b) => b.value_cents - a.value_cents);
  }, [overview, scope, scopedAccounts]);

  const handleSyncDocuments = async () => {
    setSyncing(true);
    setError(null);
    setBanner(null);
    try {
      const res = await api.syncInvestmentDocuments();
      setBanner(
        `Synced ${res.statements_synced} statement${res.statements_synced === 1 ? '' : 's'} and ${res.holdings_synced} holding position${res.holdings_synced === 1 ? '' : 's'} from ${res.documents_scanned} archived document${res.documents_scanned === 1 ? '' : 's'}.`
      );
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed syncing investment documents');
    } finally {
      setSyncing(false);
    }
  };

  const openAddHolding = () => {
    const defaultAcct = selectedAccountId ?? rawAccounts[0]?.id ?? '';
    setHoldingForm(createEmptyHoldingForm(defaultAcct));
    setHoldingModalErr(null);
    setHoldingModalOpen(true);
  };

  const openEditHolding = (h: InvestmentHoldingView) => {
    setHoldingForm(holdingToForm(h));
    setHoldingModalErr(null);
    setHoldingModalOpen(true);
  };

  const handleSaveHolding = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!holdingForm.symbol.trim() || !holdingForm.account_id) {
      setHoldingModalErr('Account and ticker symbol are required.');
      return;
    }
    setSavingHolding(true);
    setHoldingModalErr(null);
    try {
      const qty = Number.parseFloat(holdingForm.quantity) || 0;
      const mv =
        holdingForm.market_value_cents > 0
          ? holdingForm.market_value_cents
          : Math.round(qty * holdingForm.price_cents);

      if (holdingForm.id) {
        await api.updateInvestmentHolding(holdingForm.id, {
          symbol: holdingForm.symbol.trim().toUpperCase(),
          name: holdingForm.name.trim(),
          asset_class: holdingForm.asset_class,
          quantity: qty,
          price_cents: holdingForm.price_cents,
          market_value_cents: mv,
          cost_basis_cents: holdingForm.has_cost_basis ? holdingForm.cost_basis_cents : null,
          est_annual_income_cents: holdingForm.has_income
            ? holdingForm.est_annual_income_cents
            : null,
          notes: holdingForm.notes.trim(),
        });
      } else {
        await api.createInvestmentHolding({
          account_id: holdingForm.account_id,
          as_of_date: holdingForm.as_of_date,
          symbol: holdingForm.symbol.trim().toUpperCase(),
          name: holdingForm.name.trim(),
          asset_class: holdingForm.asset_class,
          quantity: qty,
          price_cents: holdingForm.price_cents,
          market_value_cents: mv,
          cost_basis_cents: holdingForm.has_cost_basis ? holdingForm.cost_basis_cents : null,
          est_annual_income_cents: holdingForm.has_income
            ? holdingForm.est_annual_income_cents
            : null,
          notes: holdingForm.notes.trim(),
        });
      }
      setHoldingModalOpen(false);
      await load();
    } catch (err) {
      setHoldingModalErr(err instanceof Error ? err.message : 'Failed saving holding');
    } finally {
      setSavingHolding(false);
    }
  };

  const handleDeleteHolding = async (id: string) => {
    if (!confirm('Delete this holding record?')) return;
    try {
      await api.deleteInvestmentHolding(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting holding');
    }
  };

  const openAddStatement = () => {
    const defaultAcct = selectedAccountId ?? rawAccounts[0]?.id ?? '';
    const acctSum = accounts.find((a) => a.account.id === defaultAcct);
    const form = createEmptyStatementForm(defaultAcct);
    if (acctSum) {
      form.beginning_balance_cents = acctSum.account.current_balance_cents;
      form.ending_balance_cents = acctSum.account.current_balance_cents;
      form.has_vested = acctSum.vested_balance_cents !== null;
      form.vested_balance_cents = acctSum.vested_balance_cents ?? 0;
    }
    setStmtForm(form);
    setStmtModalErr(null);
    setStmtModalOpen(true);
  };

  const handleSaveStatement = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!stmtForm.account_id || !stmtForm.statement_date) {
      setStmtModalErr('Account and statement date are required.');
      return;
    }
    setSavingStmt(true);
    setStmtModalErr(null);
    try {
      await api.upsertInvestmentStatement({
        account_id: stmtForm.account_id,
        statement_date: stmtForm.statement_date,
        period_start: stmtForm.period_start || null,
        beginning_balance_cents: stmtForm.beginning_balance_cents,
        ending_balance_cents: stmtForm.ending_balance_cents,
        cash_balance_cents: stmtForm.cash_balance_cents,
        employee_contributions_cents: stmtForm.employee_contributions_cents,
        employer_contributions_cents: stmtForm.employer_contributions_cents,
        ytd_employee_contributions_cents: stmtForm.ytd_employee_contributions_cents,
        ytd_employer_contributions_cents: stmtForm.ytd_employer_contributions_cents,
        dividends_cents: stmtForm.dividends_cents,
        ytd_dividends_cents: stmtForm.ytd_dividends_cents,
        fees_cents: stmtForm.fees_cents,
        gain_loss_cents: stmtForm.gain_loss_cents,
        ytd_gain_loss_cents: stmtForm.ytd_gain_loss_cents,
        vested_balance_cents: stmtForm.has_vested ? stmtForm.vested_balance_cents : null,
        update_balance_snapshot: stmtForm.update_balance_snapshot,
        notes: stmtForm.notes.trim(),
      });
      setStmtModalOpen(false);
      await load();
    } catch (err) {
      setStmtModalErr(err instanceof Error ? err.message : 'Failed saving statement');
    } finally {
      setSavingStmt(false);
    }
  };

  const handleDeleteStatement = async (id: string) => {
    if (!confirm('Delete this investment statement and its parsed holdings?')) return;
    try {
      await api.deleteInvestmentStatement(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting statement');
    }
  };

  const handleSaveProjection = async (next: ProjectionSettingsPayload) => {
    const saved = await api.saveProjectionSettings(next);
    setOverview((prev) => (prev ? { ...prev, projection_settings: saved } : prev));
  };

  const scrollToTarget = (target: string) => {
    const el = document.querySelector(`[data-ai-target="${target}"]`);
    el?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  };

  const grossHoldingsSum = useMemo(
    () => scopedAssetAllocation.reduce((s, b) => s + b.value_cents, 0),
    [scopedAssetAllocation]
  );

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Investments &amp; Retirement</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Past performance, holdings &amp; allocation breakdowns, employer match tracking, and
            long-term retirement projections
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void handleSyncDocuments()}
            disabled={syncing}
            title="Re-extract holdings and performance from committed investment PDF statements"
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800 disabled:opacity-60"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${syncing ? 'animate-spin' : ''}`} />
            {syncing ? 'Syncing...' : 'Sync Statements'}
            {overview && overview.unparsed_statement_docs > 0 && (
              <span className="rounded-full bg-indigo-600 px-1.5 py-0.5 text-[10px] text-white">
                {overview.unparsed_statement_docs}
              </span>
            )}
          </button>

          {onNavigate && (
            <button
              type="button"
              onClick={() => onNavigate('documents')}
              className="inline-flex items-center gap-1.5 rounded-xl border border-indigo-500/40 bg-indigo-500/10 px-3 py-2 text-xs font-semibold text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300"
            >
              <Upload className="h-3.5 w-3.5" />
              Import Statement PDF
            </button>
          )}

          {rawAccounts.length > 0 && (
            <button
              type="button"
              onClick={openAddStatement}
              className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
            >
              <Plus className="h-3.5 w-3.5" />
              Log Statement
            </button>
          )}
        </div>
      </div>

      {/* Scope Filter Pills + Quick Section Jumps */}
      {accounts.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200/80 bg-white px-4 py-2.5 dark:border-slate-800/80 dark:bg-slate-900/80">
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                ['all', 'All Accounts'],
                ['retirement', 'Retirement & HSA'],
                ['brokerage', 'Brokerage'],
              ] as const
            ).map(([key, lbl]) => (
              <button
                key={key}
                type="button"
                onClick={() => setScope(key)}
                className={`rounded-xl px-3 py-1.5 text-xs font-semibold transition ${
                  scope === key
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800'
                }`}
              >
                {lbl}
              </button>
            ))}
            <span className="mx-1 h-4 w-px bg-slate-200 dark:bg-slate-800" />
            {accounts.map((a) => (
              <button
                key={a.account.id}
                type="button"
                onClick={() => setScope(scope === a.account.id ? 'all' : a.account.id)}
                className={`rounded-xl px-2.5 py-1.5 text-xs font-medium transition ${
                  scope === a.account.id
                    ? 'bg-emerald-600 text-white'
                    : 'border border-slate-200 text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:text-slate-300 dark:hover:bg-slate-800'
                }`}
              >
                {a.account.name}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1 text-[11px] font-semibold text-slate-500">
            <button
              type="button"
              onClick={() => scrollToTarget('investments-performance')}
              className="rounded-lg px-2 py-1 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
            >
              Performance
            </button>
            <button
              type="button"
              onClick={() => scrollToTarget('investments-holdings')}
              className="rounded-lg px-2 py-1 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
            >
              Holdings
            </button>
            <button
              type="button"
              onClick={() => scrollToTarget('investments-projections')}
              className="rounded-lg px-2 py-1 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
            >
              Projections
            </button>
            <button
              type="button"
              onClick={() => scrollToTarget('investments-statements')}
              className="rounded-lg px-2 py-1 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
            >
              Statements
            </button>
          </div>
        </div>
      )}

      {error && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-400">
          <span>{error}</span>
          <button type="button" onClick={() => setError(null)} className="rounded p-0.5">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {banner && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-400">
          <span>{banner}</span>
          <button type="button" onClick={() => setBanner(null)} className="rounded p-0.5">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {loading ? (
        <div className="flex min-h-[260px] items-center justify-center text-slate-400">
          <div className="h-7 w-7 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
        </div>
      ) : accounts.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-10 text-center dark:border-slate-800 dark:bg-slate-900/60">
          <div className="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-2xl bg-indigo-500/15 text-indigo-400">
            <PieChartIcon className="h-6 w-6" />
          </div>
          <h2 className="text-base font-semibold">No Investment or Retirement Accounts Yet</h2>
          <p className="mx-auto mt-1.5 max-w-md text-xs text-slate-500 dark:text-slate-400">
            Add a Brokerage, 401(k)/IRA Retirement, or HSA account under <strong>Net Worth</strong>,
            or drop your brokerage/401(k) statement PDFs into <strong>Inbox &amp; Staging</strong>.
          </p>
          <div className="mt-5 flex flex-wrap justify-center gap-2">
            {onNavigate && (
              <>
                <button
                  type="button"
                  onClick={() => onNavigate('documents')}
                  className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
                >
                  <Upload className="h-4 w-4" />
                  Import Statements
                </button>
                <button
                  type="button"
                  onClick={() => onNavigate('networth')}
                  className="inline-flex items-center gap-2 rounded-xl border border-slate-300 px-4 py-2 text-xs font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
                >
                  <Plus className="h-4 w-4" />
                  Add Account in Net Worth
                </button>
              </>
            )}
          </div>
        </div>
      ) : (
        <>
          {/* KPI Strip */}
          {scopedKpis && (
            <div
              data-ai-target="investments-kpis"
              className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4"
            >
              <KpiCard
                label="Total Portfolio Value"
                value={formatMoney(scopedKpis.total_value_cents)}
                trend={
                  scopedKpis.latest_period_return_pct !== null
                    ? {
                        label: `${formatPct(scopedKpis.latest_period_return_pct, true)} latest period`,
                        tone:
                          scopedKpis.latest_period_return_pct > 0
                            ? 'positive'
                            : scopedKpis.latest_period_return_pct < 0
                              ? 'negative'
                              : 'neutral',
                      }
                    : undefined
                }
                subtext={`Retirement ${formatMoney(scopedKpis.retirement_value_cents, { compact: true })} • Brokerage ${formatMoney(scopedKpis.brokerage_value_cents, { compact: true })}${scopedKpis.hsa_value_cents > 0 ? ` • HSA ${formatMoney(scopedKpis.hsa_value_cents, { compact: true })}` : ''}`}
                icon={<Briefcase className="h-4 w-4" />}
                accent="indigo"
              />

              <KpiCard
                label={`${scopedKpis.ytd_year} Market Gain & Unrealized P/L`}
                value={
                  scopedKpis.ytd_gain_loss_cents !== 0
                    ? formatMoney(scopedKpis.ytd_gain_loss_cents, { showSign: true })
                    : scopedKpis.total_cost_basis_cents > 0
                      ? formatMoney(scopedKpis.total_unrealized_gain_cents, { showSign: true })
                      : formatMoney(0)
                }
                trend={
                  scopedKpis.total_unrealized_gain_pct !== null
                    ? {
                        label: `${formatPct(scopedKpis.total_unrealized_gain_pct, true)} on cost basis`,
                        tone:
                          scopedKpis.total_unrealized_gain_cents >= 0 ? 'positive' : 'negative',
                      }
                    : undefined
                }
                subtext={
                  scopedKpis.total_cost_basis_cents > 0
                    ? `Tracked Unrealized P/L: ${formatMoney(scopedKpis.total_unrealized_gain_cents, { showSign: true })} (basis ${formatMoney(scopedKpis.total_cost_basis_cents, { compact: true })})`
                    : `YTD Dividends: ${formatMoney(scopedKpis.ytd_dividends_cents)}`
                }
                icon={<TrendingUp className="h-4 w-4" />}
                accent={
                  scopedKpis.ytd_gain_loss_cents >= 0 && scopedKpis.total_unrealized_gain_cents >= 0
                    ? 'emerald'
                    : 'rose'
                }
              />

              <KpiCard
                label={`${scopedKpis.ytd_year} Contributions & Match`}
                value={formatMoney(
                  scopedKpis.ytd_employee_contributions_cents +
                    scopedKpis.ytd_employer_contributions_cents
                )}
                trend={
                  scopedKpis.ytd_employer_contributions_cents > 0
                    ? {
                        label: `+${formatMoney(scopedKpis.ytd_employer_contributions_cents)} match`,
                        tone: 'positive',
                      }
                    : undefined
                }
                subtext={`Your Contribs ${formatMoney(scopedKpis.ytd_employee_contributions_cents)} • Employer Match ${formatMoney(scopedKpis.ytd_employer_contributions_cents)}`}
                icon={<PiggyBank className="h-4 w-4" />}
                accent="amber"
              />

              <KpiCard
                label={
                  scopedKpis.est_annual_dividend_income_cents > 0
                    ? 'Est. Annual Dividends & Vested'
                    : 'Vested Portfolio & Dividends'
                }
                value={
                  scopedKpis.est_annual_dividend_income_cents > 0
                    ? `${formatMoney(scopedKpis.est_annual_dividend_income_cents)}/yr`
                    : formatMoney(scopedKpis.total_vested_cents)
                }
                trend={
                  scopedKpis.portfolio_yield_pct !== null
                    ? {
                        label: `${scopedKpis.portfolio_yield_pct.toFixed(2)}% avg yield`,
                        tone: 'neutral',
                      }
                    : undefined
                }
                subtext={
                  scopedKpis.unvested_cents > 0
                    ? `Vested ${formatMoney(scopedKpis.total_vested_cents, { compact: true })} (${formatMoney(scopedKpis.unvested_cents)} unvested) • YTD Divs ${formatMoney(scopedKpis.ytd_dividends_cents)}`
                    : `100% Vested • YTD Dividends ${formatMoney(scopedKpis.ytd_dividends_cents)}`
                }
                icon={
                  scopedKpis.unvested_cents > 0 ? (
                    <ShieldCheck className="h-4 w-4" />
                  ) : (
                    <Coins className="h-4 w-4" />
                  )
                }
                accent="emerald"
              />
            </div>
          )}

          {/* Account Summary Cards */}
          <div
            data-ai-target="investments-accounts"
            className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4"
          >
            {scopedAccounts.map((acc: InvestmentAccountSummary) => {
              const isSelected = scope === acc.account.id;
              return (
                <div
                  key={acc.account.id}
                  onClick={() => setScope(isSelected ? 'all' : acc.account.id)}
                  className={`cursor-pointer rounded-2xl border p-4 transition ${
                    isSelected
                      ? 'border-indigo-500/60 bg-indigo-500/5 ring-1 ring-indigo-500/30 dark:bg-indigo-500/10'
                      : 'border-slate-200/80 bg-white hover:border-indigo-500/40 dark:border-slate-800/80 dark:bg-slate-900/80'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="truncate text-sm font-semibold">{acc.account.name}</div>
                      <div className="truncate text-[11px] text-slate-500">
                        {acc.account.institution}
                        {acc.account.last_four ? ` ••${acc.account.last_four}` : ''}
                      </div>
                    </div>
                    <span
                      className={`shrink-0 rounded-lg px-2 py-0.5 text-[10px] font-semibold ${
                        TAX_BUCKET_STYLE[acc.tax_bucket] ?? 'bg-slate-500/15 text-slate-400'
                      }`}
                    >
                      {acc.tax_bucket === 'tax_free_roth'
                        ? 'Roth'
                        : acc.tax_bucket === 'tax_deferred'
                          ? 'Tax-Deferred'
                          : acc.tax_bucket === 'hsa'
                            ? 'HSA'
                            : 'Taxable'}
                    </span>
                  </div>

                  <div className="mt-3 flex items-baseline justify-between gap-2">
                    <span className="font-mono-num text-xl font-bold">
                      {formatMoney(acc.account.current_balance_cents)}
                    </span>
                    <span className="font-mono-num text-[11px] text-slate-500">
                      {acc.share_of_portfolio_pct.toFixed(1)}%
                    </span>
                  </div>

                  <div className="mt-3 space-y-1 border-t border-slate-200/70 pt-2.5 text-[11px] dark:border-slate-800/70">
                    {(() => {
                      const real = ytdReturns[acc.account.id];
                      const pct = real ? real.return_pct : acc.ytd_return_pct;
                      const gain = real ? real.growth_cents : acc.ytd_gain_loss_cents;
                      if (pct === null) return null;
                      return (
                        <div
                          className="flex justify-between"
                          title={
                            real
                              ? 'Growth net of deposits and withdrawals since the start of the year'
                              : 'As reported on statements'
                          }
                        >
                          <span className="text-slate-500">YTD Return</span>
                          <span
                            className={`font-mono-num font-semibold ${
                              pct >= 0 ? 'text-emerald-400' : 'text-rose-400'
                            }`}
                          >
                            {formatPct(pct, true)} (
                            {formatMoney(gain, { showSign: true, compact: true })})
                          </span>
                        </div>
                      );
                    })()}
                    {acc.unrealized_gain_cents !== null && (
                      <div className="flex justify-between">
                        <span className="text-slate-500">Unrealized P/L</span>
                        <span
                          className={`font-mono-num font-semibold ${
                            acc.unrealized_gain_cents >= 0 ? 'text-emerald-400' : 'text-rose-400'
                          }`}
                        >
                          {formatMoney(acc.unrealized_gain_cents, { showSign: true })}
                          {acc.unrealized_gain_pct !== null
                            ? ` (${formatPct(acc.unrealized_gain_pct, true)})`
                            : ''}
                        </span>
                      </div>
                    )}
                    {(acc.ytd_employee_contributions_cents > 0 ||
                      acc.ytd_employer_contributions_cents > 0) && (
                      <div className="flex justify-between">
                        <span className="text-slate-500">YTD Contribs / Match</span>
                        <span className="font-mono-num">
                          <span className="text-indigo-400">
                            {formatMoney(acc.ytd_employee_contributions_cents, { compact: true })}
                          </span>
                          {acc.ytd_employer_contributions_cents > 0 && (
                            <span className="text-amber-400">
                              {' '}
                              + {formatMoney(acc.ytd_employer_contributions_cents, { compact: true })}
                            </span>
                          )}
                        </span>
                      </div>
                    )}
                    {acc.cash_balance_cents < 0 && (
                      <div className="flex justify-between">
                        <span className="text-slate-500">Margin Balance</span>
                        <span className="font-mono-num text-amber-400">
                          {formatMoney(acc.cash_balance_cents)}
                        </span>
                      </div>
                    )}
                    {acc.vested_balance_cents !== null && (
                      <div className="flex justify-between">
                        <span className="text-slate-500">Vested Balance</span>
                        <span className="font-mono-num text-emerald-400">
                          {formatMoney(acc.vested_balance_cents)} (
                          {acc.account.current_balance_cents > 0
                            ? `${((acc.vested_balance_cents / acc.account.current_balance_cents) * 100).toFixed(0)}%`
                            : '100%'}
                          )
                        </span>
                      </div>
                    )}
                    <div className="flex items-center justify-between pt-1 text-[10px] text-slate-500">
                      <span>
                        {acc.holdings_count} holding{acc.holdings_count === 1 ? '' : 's'} •{' '}
                        {acc.statement_count} stmt{acc.statement_count === 1 ? '' : 's'}
                      </span>
                      {acc.latest_document_id && onOpenDocuments && (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onOpenDocuments({
                              documentKind: 'balance_statement',
                              documentId: acc.latest_document_id!,
                            });
                          }}
                          className="inline-flex items-center gap-1 font-semibold text-indigo-400 hover:text-indigo-300"
                        >
                          <FileText className="h-3 w-3" />
                          PDF
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>

          <ReturnsCard />

          {/* Past Performance Charts Row */}
          <div
            data-ai-target="investments-performance"
            className="grid gap-6 lg:grid-cols-12"
          >
            {/* Portfolio Value Trajectory */}
            <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-7">
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">Portfolio Value Over Time</h2>
                  <p className="text-xs text-slate-500">
                    Historical balance trajectory from statements and balance snapshots
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  {!selectedAccountId && (
                    <div className="flex rounded-xl border border-slate-200 bg-slate-50 p-0.5 text-[11px] font-semibold dark:border-slate-800 dark:bg-slate-950">
                      {(
                        [
                          ['by_type', 'By Type'],
                          ['by_account', 'By Account'],
                          ['total', 'Total'],
                        ] as const
                      ).map(([m, lbl]) => (
                        <button
                          key={m}
                          type="button"
                          onClick={() => setHistoryMode(m)}
                          className={`rounded-lg px-2 py-1 ${
                            historyMode === m
                              ? 'bg-indigo-600 text-white'
                              : 'text-slate-500 hover:text-slate-200'
                          }`}
                        >
                          {lbl}
                        </button>
                      ))}
                    </div>
                  )}
                  <div className="flex rounded-xl border border-slate-200 bg-slate-50 p-0.5 text-[11px] font-semibold dark:border-slate-800 dark:bg-slate-950">
                    {(['6m', '1y', '2y', 'all'] as const).map((r) => (
                      <button
                        key={r}
                        type="button"
                        onClick={() => setHistoryRange(r)}
                        className={`rounded-lg px-2 py-1 uppercase ${
                          historyRange === r
                            ? 'bg-slate-700 text-white'
                            : 'text-slate-500 hover:text-slate-200'
                        }`}
                      >
                        {r}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
              <PortfolioHistoryChart
                data={scopedHistory}
                accounts={scopedAccounts}
                mode={historyMode}
                selectedAccountId={selectedAccountId}
              />
            </div>

            {/* Period Performance Attribution */}
            <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-5">
              <div className="mb-3">
                <h2 className="text-base font-semibold">Performance Attribution</h2>
                <p className="text-xs text-slate-500">
                  Your contributions, employer match, dividends, and market gain/loss by statement
                  period
                </p>
              </div>
              <PerformanceAttributionChart statements={scopedStatements} />
            </div>
          </div>

          {/* Allocation Breakdowns (Asset Class + Tax Treatment / By Account) */}
          <div
            data-ai-target="investments-allocation"
            className="grid gap-6 lg:grid-cols-12"
          >
            <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-6">
              <div className="mb-3 flex items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">Asset Class Allocation</h2>
                  <p className="text-xs text-slate-500">
                    Click any asset class to filter the holdings table below
                  </p>
                </div>
                {assetClassFilter && (
                  <button
                    type="button"
                    onClick={() => setAssetClassFilter(null)}
                    className="inline-flex items-center gap-1 rounded-lg bg-indigo-500/15 px-2 py-1 text-[11px] font-semibold text-indigo-400"
                  >
                    Clear Filter
                    <X className="h-3 w-3" />
                  </button>
                )}
              </div>
              <AllocationDonutChart
                buckets={scopedAssetAllocation}
                centerLabel="Gross Assets"
                centerValueCents={grossHoldingsSum}
                activeKey={assetClassFilter}
                onSelectKey={(k) =>
                  setAssetClassFilter((prev) => (prev === k ? null : k === 'unitemized' ? null : k))
                }
              />
            </div>

            <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80 lg:col-span-6">
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-base font-semibold">
                    {rightDonutMode === 'tax' ? 'Tax Treatment Breakdown' : 'Account Breakdown'}
                  </h2>
                  <p className="text-xs text-slate-500">
                    {rightDonutMode === 'tax'
                      ? 'Balance across Tax-Free Roth, Tax-Deferred, Taxable, and HSA'
                      : 'Portfolio concentration across individual accounts'}
                  </p>
                </div>
                <div className="flex rounded-xl border border-slate-200 bg-slate-50 p-0.5 text-[11px] font-semibold dark:border-slate-800 dark:bg-slate-950">
                  <button
                    type="button"
                    onClick={() => setRightDonutMode('tax')}
                    className={`rounded-lg px-2.5 py-1 ${
                      rightDonutMode === 'tax'
                        ? 'bg-indigo-600 text-white'
                        : 'text-slate-500 hover:text-slate-200'
                    }`}
                  >
                    Tax Bucket
                  </button>
                  <button
                    type="button"
                    onClick={() => setRightDonutMode('account')}
                    className={`rounded-lg px-2.5 py-1 ${
                      rightDonutMode === 'account'
                        ? 'bg-indigo-600 text-white'
                        : 'text-slate-500 hover:text-slate-200'
                    }`}
                  >
                    By Account
                  </button>
                </div>
              </div>
              <AllocationDonutChart
                buckets={rightDonutMode === 'tax' ? scopedTaxBuckets : accountDonutBuckets}
                centerLabel="Net Portfolio"
                centerValueCents={scopedKpis?.total_value_cents ?? 0}
                activeKey={rightDonutMode === 'account' ? selectedAccountId : null}
                onSelectKey={
                  rightDonutMode === 'account'
                    ? (k) => setScope((prev) => (prev === k ? 'all' : k))
                    : undefined
                }
              />
            </div>
          </div>

          {/* Holdings Breakdown Table */}
          <HoldingsBreakdownCard
            holdings={scopedHoldings}
            aggregatedHoldings={scopedAggregatedHoldings}
            selectedAccountId={selectedAccountId}
            assetClassFilter={assetClassFilter}
            onChangeAssetClassFilter={setAssetClassFilter}
            onAddHolding={openAddHolding}
            onEditHolding={openEditHolding}
            onDeleteHolding={(id) => void handleDeleteHolding(id)}
          />

          {/* Interactive Retirement & Investment Projections Studio */}
          {overview && (
            <RetirementProjectionSection
              accounts={accounts}
              initialSettings={overview.projection_settings}
              detectedDefaults={overview.detected_defaults}
              onSaveSettings={handleSaveProjection}
            />
          )}

          {/* Statement History Table */}
          <div
            data-ai-target="investments-statements"
            className="rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
          >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 px-5 py-4 dark:border-slate-800">
              <div>
                <h2 className="text-base font-semibold">Past Statement &amp; Performance History</h2>
                <p className="text-xs text-slate-500">
                  Recorded periodic brokerage, IRA, and 401(k) statements with Modified Dietz period
                  returns
                </p>
              </div>
              <span className="text-xs text-slate-500">
                {scopedStatements.length} statement{scopedStatements.length === 1 ? '' : 's'}
              </span>
            </div>

            {scopedStatements.length === 0 ? (
              <div className="px-5 py-8 text-center text-xs text-slate-500">
                No periodic investment statements recorded yet. Click &quot;Sync Statements&quot; or
                &quot;Log Statement&quot; above.
              </div>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-left text-xs">
                  <thead className="border-b border-slate-200 bg-slate-50/70 text-[11px] uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
                    <tr>
                      <th className="px-3 py-2.5">Statement Date</th>
                      <th className="px-3 py-2.5">Account</th>
                      <th className="px-3 py-2.5 text-right">Beginning</th>
                      <th className="px-3 py-2.5 text-right">Your Contribs</th>
                      <th className="px-3 py-2.5 text-right">Employer Match</th>
                      <th className="px-3 py-2.5 text-right">Dividends</th>
                      <th className="px-3 py-2.5 text-right">Gain / Loss</th>
                      <th className="px-3 py-2.5 text-right">Return</th>
                      <th className="px-3 py-2.5 text-right">Ending Bal.</th>
                      <th className="px-3 py-2.5 text-right">Holdings</th>
                      <th className="px-3 py-2.5 text-right">Actions</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800/70">
                    {scopedStatements.map((s) => (
                      <tr
                        key={s.id}
                        className="transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
                      >
                        <td className="px-3 py-2.5 font-mono-num">
                          <div className="font-semibold">{s.statement_date}</div>
                          {s.period_start && (
                            <div className="text-[10px] text-slate-500">from {s.period_start}</div>
                          )}
                        </td>
                        <td className="px-3 py-2.5">
                          <div className="font-medium">{s.account_name}</div>
                          {s.vested_balance_cents !== null && (
                            <div className="text-[10px] text-emerald-400">
                              Vested: {formatMoney(s.vested_balance_cents)}
                            </div>
                          )}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num text-slate-500">
                          {formatMoney(s.beginning_balance_cents)}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num text-indigo-400">
                          {s.employee_contributions_cents > 0
                            ? formatMoney(s.employee_contributions_cents)
                            : '—'}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num text-amber-400">
                          {s.employer_contributions_cents > 0
                            ? formatMoney(s.employer_contributions_cents)
                            : '—'}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num text-sky-400">
                          {s.dividends_cents > 0 ? formatMoney(s.dividends_cents) : '—'}
                        </td>
                        <td
                          className={`px-3 py-2.5 text-right font-mono-num font-semibold ${
                            s.gain_loss_cents > 0
                              ? 'text-emerald-400'
                              : s.gain_loss_cents < 0
                                ? 'text-rose-400'
                                : 'text-slate-500'
                          }`}
                        >
                          {s.gain_loss_cents !== 0
                            ? formatMoney(s.gain_loss_cents, { showSign: true })
                            : '—'}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num">
                          {s.period_return_pct !== null ? (
                            <span
                              className={`rounded-md px-1.5 py-0.5 text-[11px] font-semibold ${
                                s.period_return_pct >= 0
                                  ? 'bg-emerald-500/15 text-emerald-400'
                                  : 'bg-rose-500/15 text-rose-400'
                              }`}
                            >
                              {formatPct(s.period_return_pct, true)}
                            </span>
                          ) : (
                            <span className="text-slate-500">—</span>
                          )}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num font-bold">
                          {formatMoney(s.ending_balance_cents)}
                        </td>
                        <td className="px-3 py-2.5 text-right font-mono-num text-slate-500">
                          {s.holdings_count}
                        </td>
                        <td className="px-3 py-2.5 text-right">
                          <div className="inline-flex items-center gap-1">
                            {s.document_id && onOpenDocuments && (
                              <button
                                type="button"
                                onClick={() =>
                                  onOpenDocuments({
                                    documentKind: 'balance_statement',
                                    documentId: s.document_id!,
                                  })
                                }
                                title={s.document_filename ?? 'View source PDF'}
                                className="rounded-lg p-1.5 text-indigo-400 hover:bg-indigo-500/10"
                              >
                                <FileText className="h-3.5 w-3.5" />
                              </button>
                            )}
                            <button
                              type="button"
                              onClick={() => void handleDeleteStatement(s.id)}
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
            )}
          </div>
        </>
      )}

      {/* Modals */}
      <HoldingModal
        open={holdingModalOpen}
        form={holdingForm}
        accounts={rawAccounts}
        saving={savingHolding}
        error={holdingModalErr}
        onChange={setHoldingForm}
        onClose={() => setHoldingModalOpen(false)}
        onSubmit={(e) => void handleSaveHolding(e)}
      />

      <InvestmentStatementModal
        open={stmtModalOpen}
        form={stmtForm}
        accounts={rawAccounts}
        saving={savingStmt}
        error={stmtModalErr}
        onChange={setStmtForm}
        onClose={() => setStmtModalOpen(false)}
        onSubmit={(e) => void handleSaveStatement(e)}
      />
    </div>
  );
}
