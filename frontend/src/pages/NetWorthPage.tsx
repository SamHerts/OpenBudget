import React, { useCallback, useEffect, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeftRight,
  Building2,
  ClipboardCheck,
  CreditCard,
  History,
  Landmark,
  Pencil,
  Plus,
  Trash2,
  TrendingUp,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import { accountTypeLabel, formatMoney, todayDateKey } from '../lib/format';
import type {
  Account,
  BalanceSnapshot,
  BalanceWarning,
  NetWorthPoint,
  NetWorthViewIntent,
  TransactionsFilterIntent,
} from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import { NetWorthStackedChart } from '../components/charts/NetWorthCharts';
import { Modal } from '../components/Modal';
import { MoneyInput } from '../components/MoneyInput';
import { AccountDetailView } from '../components/accounts/AccountDetailView';

interface NetWorthPageProps {
  viewIntent?: NetWorthViewIntent | null;
  intentVersion?: number;
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
}

interface AccountFormState {
  name: string;
  institution: string;
  account_type: string;
  last_four: string;
  balance_cents: number;
  include_in_net_worth: boolean;
  /** null follows the account type's default (see defaultIncludeInCashFlow). */
  include_in_cash_flow: boolean | null;
  notes: string;
}

/** Investment, retirement and HSA accounts stay out of cash flow unless chosen. */
function defaultIncludeInCashFlow(accountType: string): boolean {
  return !['investment', 'retirement', 'hsa'].includes(accountType);
}

const EMPTY_ACCOUNT_FORM: AccountFormState = {
  name: '',
  institution: '',
  account_type: 'checking',
  last_four: '',
  balance_cents: 0,
  include_in_net_worth: true,
  include_in_cash_flow: null,
  notes: '',
};

export function NetWorthPage({
  viewIntent,
  intentVersion = 0,
  onOpenTransactions,
}: NetWorthPageProps) {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [history, setHistory] = useState<NetWorthPoint[]>([]);
  const [rangeMonths, setRangeMonths] = useState<number>(() => viewIntent?.months ?? 12);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (viewIntent?.months !== undefined) {
      setRangeMonths(viewIntent.months);
    }
  }, [intentVersion, viewIntent]);

  // Add / Edit account modal
  const [accountModalOpen, setAccountModalOpen] = useState(false);
  const [editingAccountId, setEditingAccountId] = useState<string | null>(null);
  const [accountForm, setAccountForm] = useState<AccountFormState>(EMPTY_ACCOUNT_FORM);
  const [savingAccount, setSavingAccount] = useState(false);
  const [accountModalError, setAccountModalError] = useState<string | null>(null);

  // Bulk Monthly Check-In modal
  const [checkInOpen, setCheckInOpen] = useState(false);
  const [checkInDate, setCheckInDate] = useState(todayDateKey);
  const [checkInValues, setCheckInValues] = useState<Record<string, number>>({});
  const [savingCheckIn, setSavingCheckIn] = useState(false);

  // Single account snapshots history modal
  const [historyAcct, setHistoryAcct] = useState<Account | null>(null);
  const [snapshots, setSnapshots] = useState<BalanceSnapshot[]>([]);
  const [snapDate, setSnapDate] = useState(todayDateKey);
  const [snapValCents, setSnapValCents] = useState(0);
  const [savingSnapshot, setSavingSnapshot] = useState(false);

  // Account detail drill-in and unexplained-balance warnings
  const [detailAccountId, setDetailAccountId] = useState<string | null>(null);
  const [balanceWarnings, setBalanceWarnings] = useState<BalanceWarning[]>([]);

  const load = useCallback(async () => {
    try {
      const [a, h, w] = await Promise.all([
        api.listAccounts(),
        api.netWorthHistory(rangeMonths),
        api.listBalanceWarnings(),
      ]);
      setAccounts(a);
      setHistory(h);
      setBalanceWarnings(w);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading net worth data');
    }
  }, [rangeMonths]);

  useEffect(() => {
    void load();
  }, [load]);

  const activeAccounts = accounts.filter((a) => a.is_archived === 0);
  const assets = activeAccounts.filter((a) => a.account_class === 'asset');
  const liabilities = activeAccounts.filter((a) => a.account_class === 'liability');

  const latest = history[history.length - 1];
  const prev = history.length >= 2 ? history[history.length - 2] : null;
  const momDelta = latest && prev ? latest.net_worth_cents - prev.net_worth_cents : 0;

  const openAddAccount = () => {
    setEditingAccountId(null);
    setAccountForm(EMPTY_ACCOUNT_FORM);
    setAccountModalError(null);
    setAccountModalOpen(true);
  };

  const openEditAccount = (acct: Account) => {
    setEditingAccountId(acct.id);
    setAccountForm({
      name: acct.name,
      institution: acct.institution,
      account_type: acct.account_type,
      last_four: acct.last_four ?? '',
      balance_cents: acct.current_balance_cents,
      include_in_net_worth: acct.include_in_net_worth === 1,
      include_in_cash_flow: acct.include_in_cash_flow === 1,
      notes: acct.notes,
    });
    setAccountModalError(null);
    setAccountModalOpen(true);
  };

  const openCheckIn = () => {
    const map: Record<string, number> = {};
    for (const a of activeAccounts) {
      map[a.id] = a.current_balance_cents;
    }
    setCheckInValues(map);
    setCheckInOpen(true);
  };

  const handleSaveCheckIn = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingCheckIn(true);
    setError(null);
    try {
      const entries = Object.entries(checkInValues).map(([account_id, balance_cents]) => ({
        account_id,
        balance_cents,
      }));
      await api.bulkCheckIn({
        snapshot_date: checkInDate,
        notes: 'Monthly balance check-in',
        entries,
      });
      setCheckInOpen(false);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed recording monthly check-in');
    } finally {
      setSavingCheckIn(false);
    }
  };

  const handleSaveAccount = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingAccount(true);
    setAccountModalError(null);
    try {
      const payload = {
        name: accountForm.name.trim(),
        institution: accountForm.institution.trim(),
        account_type: accountForm.account_type,
        last_four: accountForm.last_four.trim() || undefined,
        current_balance_cents: accountForm.balance_cents,
        include_in_net_worth: accountForm.include_in_net_worth,
        include_in_cash_flow: accountForm.include_in_cash_flow ?? undefined,
        notes: accountForm.notes,
      };
      if (editingAccountId) {
        // Send the balance only when it was edited: echoing the stored value back records a
        // "manual" snapshot dated today that outranks older-dated statement balances.
        const original = accounts.find((a) => a.id === editingAccountId);
        const balanceChanged = original?.current_balance_cents !== accountForm.balance_cents;
        await api.updateAccount(editingAccountId, {
          ...payload,
          current_balance_cents: balanceChanged ? accountForm.balance_cents : undefined,
        });
      } else {
        await api.createAccount(payload);
      }
      setAccountModalOpen(false);
      setEditingAccountId(null);
      setAccountForm(EMPTY_ACCOUNT_FORM);
      await load();
    } catch (err) {
      setAccountModalError(err instanceof Error ? err.message : 'Failed saving account');
    } finally {
      setSavingAccount(false);
    }
  };

  const openSnapshots = async (acct: Account) => {
    setHistoryAcct(acct);
    setSnapValCents(acct.current_balance_cents);
    setError(null);
    try {
      const list = await api.listSnapshots(acct.id);
      setSnapshots(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading balance snapshots');
    }
  };

  const handleAddSnapshot = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!historyAcct) return;
    setSavingSnapshot(true);
    setError(null);
    try {
      await api.upsertSnapshot(historyAcct.id, {
        snapshot_date: snapDate,
        balance_cents: snapValCents,
      });
      const list = await api.listSnapshots(historyAcct.id);
      setSnapshots(list);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed saving balance snapshot');
    } finally {
      setSavingSnapshot(false);
    }
  };

  const handleDeleteAccount = async (id: string) => {
    if (!confirm('Delete this account and its balance history / transactions?')) return;
    setError(null);
    try {
      await api.deleteAccount(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting account');
    }
  };

  const warningCount = (accountId: string) =>
    balanceWarnings.filter((w) => w.account_id === accountId).length;

  const openAccountTransactions = (acct: Account) =>
    onOpenTransactions?.({
      accountId: acct.id,
      includeTransfers: true,
      contextTitle: `Account: ${acct.name}`,
      contextSubtitle: acct.institution || accountTypeLabel(acct.account_type),
      returnTo: 'networth',
      returnLabel: 'Back to Net Worth',
    });

  const detailAccount = detailAccountId
    ? accounts.find((a) => a.id === detailAccountId)
    : undefined;
  if (detailAccount) {
    return (
      <AccountDetailView
        accountId={detailAccount.id}
        onBack={() => setDetailAccountId(null)}
        onOpenTransactions={
          onOpenTransactions ? () => openAccountTransactions(detailAccount) : undefined
        }
      />
    );
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Net Worth &amp; Accounts</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Track cash, savings, investment accounts, retirement, and liabilities over time via
            statements or quick balance check-ins
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            onClick={openCheckIn}
            disabled={activeAccounts.length === 0}
            className="inline-flex items-center gap-2 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-2 text-xs font-semibold text-emerald-400 hover:bg-emerald-500/20 disabled:opacity-40"
          >
            <ClipboardCheck className="h-4 w-4" />
            Monthly Balance Check-In
          </button>
          <button
            onClick={openAddAccount}
            className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-4 w-4" />
            Add Account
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

      {/* KPI Row */}
      <div data-ai-target="networth-kpis" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <KpiCard
          label="Total Net Worth"
          value={formatMoney(latest?.net_worth_cents ?? 0)}
          trend={{
            label: `${formatMoney(momDelta, { showSign: true, compact: true })} MoM`,
            tone: momDelta > 0 ? 'positive' : momDelta < 0 ? 'negative' : 'neutral',
          }}
          icon={<TrendingUp className="h-4 w-4" />}
          accent="indigo"
        />
        <KpiCard
          label="Liquid Cash (Checking + Savings)"
          value={formatMoney(latest?.cash_cents ?? 0)}
          subtext="Immediately accessible balances"
          icon={<Landmark className="h-4 w-4" />}
          accent="sky"
        />
        <KpiCard
          label="Investments & Retirement"
          value={formatMoney((latest?.investments_cents ?? 0) + (latest?.retirement_cents ?? 0))}
          subtext={`Brokerage ${formatMoney(latest?.investments_cents ?? 0, { compact: true })} • Ret/HSA ${formatMoney(latest?.retirement_cents ?? 0, { compact: true })}`}
          icon={<Building2 className="h-4 w-4" />}
          accent="emerald"
        />
        <KpiCard
          label="Total Liabilities"
          value={formatMoney(latest?.liabilities_cents ?? 0)}
          subtext="Credit cards, auto/student loans, mortgage"
          icon={<CreditCard className="h-4 w-4" />}
          accent="rose"
        />
      </div>

      {/* Net Worth Chart */}
      <div
        data-ai-target="networth-chart"
        className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-base font-semibold">Net Worth Trajectory</h2>
            <p className="text-xs text-slate-500">
              Stacked assets vs. liabilities from statement snapshots &amp; monthly check-ins
            </p>
          </div>
          <div className="flex gap-1 rounded-xl border border-slate-200 p-1 dark:border-slate-800">
            {[
              { val: 6, label: '6M' },
              { val: 12, label: '12M' },
              { val: 24, label: '24M' },
              { val: 0, label: 'All' },
            ].map((opt) => (
              <button
                key={opt.val}
                onClick={() => setRangeMonths(opt.val)}
                className={`rounded-lg px-2.5 py-1 text-xs font-semibold ${
                  rangeMonths === opt.val
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>
        <NetWorthStackedChart data={history} />
      </div>

      {/* Assets & Liabilities Tables */}
      <div data-ai-target="networth-accounts" className="grid gap-6 lg:grid-cols-2">
        {[
          {
            title: 'Assets',
            total: assets.reduce((acc, a) => acc + a.current_balance_cents, 0),
            list: assets,
            tone: 'text-emerald-400',
          },
          {
            title: 'Liabilities',
            total: liabilities.reduce((acc, a) => acc + a.current_balance_cents, 0),
            list: liabilities,
            tone: 'text-rose-400',
          },
        ].map((group) => (
          <div
            key={group.title}
            className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
          >
            <div className="mb-4 flex items-center justify-between">
              <h2 className="text-base font-semibold">{group.title}</h2>
              <span className={`font-mono-num text-sm font-bold ${group.tone}`}>
                {formatMoney(group.total)}
              </span>
            </div>
            {group.list.length === 0 ? (
              <p className="py-6 text-center text-xs text-slate-500">
                No {group.title.toLowerCase()} added yet.
              </p>
            ) : (
              <div className="divide-y divide-slate-200 dark:divide-slate-800">
                {group.list.map((acct) => (
                  <div
                    key={acct.id}
                    data-ai-target={`account-${acct.id}`}
                    className="flex items-center justify-between gap-3 rounded-lg px-1 py-3 text-xs"
                  >
                    <div className="min-w-0">
                      <div className="font-semibold text-slate-900 dark:text-slate-100">
                        <button
                          type="button"
                          onClick={() => setDetailAccountId(acct.id)}
                          title={`Balance history and transfers for ${acct.name}`}
                          className="cursor-pointer text-left hover:text-indigo-500 dark:hover:text-indigo-400"
                        >
                          {acct.name}{' '}
                          {acct.last_four && (
                            <span className="font-mono-num text-slate-500">
                              ••{acct.last_four}
                            </span>
                          )}
                        </button>
                        {warningCount(acct.id) > 0 && (
                          <button
                            type="button"
                            onClick={() => setDetailAccountId(acct.id)}
                            title={`${warningCount(acct.id)} period(s) where the balance moved more than the records explain`}
                            className="ml-1.5 inline-flex items-center gap-0.5 rounded-md bg-amber-500/15 px-1.5 py-0.5 align-middle text-[10px] font-semibold text-amber-600 hover:bg-amber-500/25 dark:text-amber-400"
                          >
                            <AlertTriangle className="h-3 w-3" />
                            {warningCount(acct.id)}
                          </button>
                        )}
                      </div>
                      <div className="text-[11px] text-slate-500">
                        {acct.institution || 'Manual'} • {accountTypeLabel(acct.account_type)}
                        {acct.include_in_net_worth === 0 ? ' • Excluded from Net Worth' : ''}
                        {acct.balance_updated_at ? ` • Updated ${acct.balance_updated_at}` : ''}
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <span className={`mr-1 font-mono-num text-sm font-semibold ${group.tone}`}>
                        {formatMoney(acct.current_balance_cents)}
                      </span>
                      {onOpenTransactions && (
                        <button
                          type="button"
                          onClick={() => openAccountTransactions(acct)}
                          title="View account transactions"
                          className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                        >
                          <ArrowLeftRight className="h-4 w-4" />
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => openEditAccount(acct)}
                        title="Edit account"
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                      >
                        <Pencil className="h-4 w-4" />
                      </button>
                      <button
                        onClick={() => void openSnapshots(acct)}
                        title="View / log balance snapshots"
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                      >
                        <History className="h-4 w-4" />
                      </button>
                      <button
                        onClick={() => void handleDeleteAccount(acct.id)}
                        title="Delete account"
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
                      >
                        <Trash2 className="h-4 w-4" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        ))}
      </div>

      {/* Add / Edit Account Modal */}
      <Modal
        open={accountModalOpen}
        onClose={() => {
          setAccountModalOpen(false);
          setEditingAccountId(null);
        }}
        title={editingAccountId ? 'Edit Account' : 'Add Account'}
      >
        <form onSubmit={handleSaveAccount} className="space-y-4">
          {accountModalError && (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
              {accountModalError}
            </div>
          )}
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">Account Name *</label>
              <input
                type="text"
                required
                placeholder="Fidelity 401(k)"
                value={accountForm.name}
                onChange={(e) => setAccountForm({ ...accountForm, name: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">Institution</label>
              <input
                type="text"
                placeholder="Fidelity"
                value={accountForm.institution}
                onChange={(e) => setAccountForm({ ...accountForm, institution: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>
          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">Account Type</label>
              <select
                value={accountForm.account_type}
                onChange={(e) => setAccountForm({ ...accountForm, account_type: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              >
                <option value="checking">Checking</option>
                <option value="savings">Savings / HYSA</option>
                <option value="credit_card">Credit Card</option>
                <option value="investment">Brokerage / Investment</option>
                <option value="retirement">Retirement (401k / IRA)</option>
                <option value="hsa">HSA</option>
                <option value="asset">Real Asset (Home / Car)</option>
                <option value="loan">Loan</option>
                <option value="mortgage">Mortgage</option>
              </select>
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">Last 4 Digits</label>
              <input
                type="text"
                maxLength={4}
                placeholder="4821"
                value={accountForm.last_four}
                onChange={(e) => setAccountForm({ ...accountForm, last_four: e.target.value })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Current Balance ($)
              </label>
              <MoneyInput
                valueCents={accountForm.balance_cents}
                onChangeCents={(balance_cents) =>
                  setAccountForm({ ...accountForm, balance_cents })
                }
                placeholder="12500.00"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>
          <label className="flex items-center gap-2 text-xs">
            <input
              type="checkbox"
              checked={accountForm.include_in_net_worth}
              onChange={(e) =>
                setAccountForm({ ...accountForm, include_in_net_worth: e.target.checked })
              }
            />
            Include in Net Worth calculation
          </label>
          <label className="flex items-start gap-2 text-xs">
            <input
              type="checkbox"
              className="mt-0.5"
              checked={
                accountForm.include_in_cash_flow ??
                defaultIncludeInCashFlow(accountForm.account_type)
              }
              onChange={(e) =>
                setAccountForm({ ...accountForm, include_in_cash_flow: e.target.checked })
              }
            />
            <span>
              Include in cash flow
              <span className="block text-[11px] text-slate-500">
                Count this account&rsquo;s own income and spending on the Overview and in
                budgets. Usually off for investment and retirement accounts; money moving in
                or out of them is tracked as transfers.
              </span>
            </span>
          </label>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => {
                setAccountModalOpen(false);
                setEditingAccountId(null);
              }}
              className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={savingAccount}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              {savingAccount
                ? 'Saving...'
                : editingAccountId
                  ? 'Save Changes'
                  : 'Create Account'}
            </button>
          </div>
        </form>
      </Modal>

      {/* Monthly Balance Check-In Modal */}
      <Modal
        open={checkInOpen}
        onClose={() => setCheckInOpen(false)}
        title="Monthly Balance Check-In"
        subtitle="Update all account balances at once to record a clean Net Worth snapshot."
        maxWidth="max-w-2xl"
      >
        <form onSubmit={handleSaveCheckIn} className="space-y-4">
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">Snapshot Date</label>
            <input
              type="date"
              required
              value={checkInDate}
              onChange={(e) => setCheckInDate(e.target.value)}
              className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <div className="max-h-96 space-y-2.5 overflow-y-auto pr-1">
            {activeAccounts.map((acct) => (
              <div
                key={acct.id}
                className="flex items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-950/60 px-3.5 py-2.5"
              >
                <div>
                  <div className="text-xs font-semibold">{acct.name}</div>
                  <div className="text-[11px] text-slate-500">
                    {accountTypeLabel(acct.account_type)} ({acct.account_class})
                  </div>
                </div>
                <MoneyInput
                  valueCents={checkInValues[acct.id] ?? 0}
                  onChangeCents={(cents) => setCheckInValues({ ...checkInValues, [acct.id]: cents })}
                  aria-label={`Balance for ${acct.name}`}
                  className="w-36 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-right font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
                />
              </div>
            ))}
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setCheckInOpen(false)}
              className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={savingCheckIn}
              className="rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
            >
              {savingCheckIn ? 'Recording...' : 'Record All Snapshots'}
            </button>
          </div>
        </form>
      </Modal>

      {/* Account Snapshot History Modal */}
      <Modal
        open={!!historyAcct}
        onClose={() => setHistoryAcct(null)}
        title={historyAcct ? `${historyAcct.name} — Balance History` : ''}
      >
        <form onSubmit={handleAddSnapshot} className="mb-5 flex items-end gap-2">
          <div className="flex-1">
            <label className="mb-1 block text-[11px] text-slate-400">Date</label>
            <input
              type="date"
              required
              value={snapDate}
              onChange={(e) => setSnapDate(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <div className="flex-1">
            <label className="mb-1 block text-[11px] text-slate-400">Balance ($)</label>
            <MoneyInput
              valueCents={snapValCents}
              onChangeCents={setSnapValCents}
              aria-label="Snapshot balance"
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <button
            type="submit"
            disabled={savingSnapshot}
            className="rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            {savingSnapshot ? 'Saving...' : 'Save'}
          </button>
        </form>

        <div className="max-h-64 divide-y divide-slate-800 overflow-y-auto text-xs">
          {snapshots.map((s) => (
            <div key={s.id} className="flex items-center justify-between py-2">
              <div>
                <span className="font-mono-num font-semibold">{s.snapshot_date}</span>
                <span className="ml-2 text-[11px] text-slate-500">({s.source})</span>
              </div>
              <span className="font-mono-num font-semibold">{formatMoney(s.balance_cents)}</span>
            </div>
          ))}
        </div>
      </Modal>
    </div>
  );
}
