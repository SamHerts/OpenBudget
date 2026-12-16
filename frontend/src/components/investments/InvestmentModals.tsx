import React from 'react';
import type {
  Account,
  InvestmentAssetClass,
  InvestmentHoldingView,
} from '../../lib/types';
import { Modal } from '../Modal';
import { MoneyInput } from '../MoneyInput';

export interface HoldingFormState {
  id: string | null;
  account_id: string;
  as_of_date: string;
  symbol: string;
  name: string;
  asset_class: InvestmentAssetClass;
  quantity: string;
  price_cents: number;
  market_value_cents: number;
  has_cost_basis: boolean;
  cost_basis_cents: number;
  has_income: boolean;
  est_annual_income_cents: number;
  notes: string;
}

export function holdingToForm(h: InvestmentHoldingView): HoldingFormState {
  return {
    id: h.id,
    account_id: h.account_id,
    as_of_date: h.as_of_date,
    symbol: h.symbol,
    name: h.name,
    asset_class: (h.asset_class as InvestmentAssetClass) || 'us_equity',
    quantity: String(h.quantity),
    price_cents: h.price_cents,
    market_value_cents: h.market_value_cents,
    has_cost_basis: h.cost_basis_cents !== null,
    cost_basis_cents: h.cost_basis_cents ?? 0,
    has_income: h.est_annual_income_cents !== null && h.est_annual_income_cents > 0,
    est_annual_income_cents: h.est_annual_income_cents ?? 0,
    notes: h.notes ?? '',
  };
}

export interface StatementFormState {
  account_id: string;
  statement_date: string;
  period_start: string;
  beginning_balance_cents: number;
  ending_balance_cents: number;
  cash_balance_cents: number;
  employee_contributions_cents: number;
  employer_contributions_cents: number;
  ytd_employee_contributions_cents: number;
  ytd_employer_contributions_cents: number;
  dividends_cents: number;
  ytd_dividends_cents: number;
  fees_cents: number;
  gain_loss_cents: number;
  ytd_gain_loss_cents: number;
  has_vested: boolean;
  vested_balance_cents: number;
  update_balance_snapshot: boolean;
  notes: string;
}

export function HoldingModal({
  open,
  form,
  accounts,
  saving,
  error,
  onChange,
  onClose,
  onSubmit,
}: {
  open: boolean;
  form: HoldingFormState;
  accounts: Account[];
  saving: boolean;
  error: string | null;
  onChange: (next: HoldingFormState) => void;
  onClose: () => void;
  onSubmit: (e: React.FormEvent) => void;
}) {
  return (
    <Modal
      open={open}
      title={form.id ? `Edit Holding (${form.symbol})` : 'Add Investment Holding'}
      onClose={onClose}
    >
      <form onSubmit={onSubmit} className="space-y-3.5 text-xs">
        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-rose-400">
            {error}
          </div>
        )}

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block font-medium text-slate-500">Account</label>
            <select
              value={form.account_id}
              disabled={Boolean(form.id)}
              onChange={(e) => onChange({ ...form, account_id: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950 disabled:opacity-60"
            >
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">As-Of Date</label>
            <input
              type="date"
              value={form.as_of_date}
              disabled={Boolean(form.id)}
              onChange={(e) => onChange({ ...form, as_of_date: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950 disabled:opacity-60"
            />
          </div>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <div>
            <label className="mb-1 block font-medium text-slate-500">Ticker / Symbol</label>
            <input
              type="text"
              required
              placeholder="VOO"
              value={form.symbol}
              onChange={(e) => onChange({ ...form, symbol: e.target.value.toUpperCase() })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num uppercase dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div className="col-span-2">
            <label className="mb-1 block font-medium text-slate-500">Asset Class</label>
            <select
              value={form.asset_class}
              onChange={(e) =>
                onChange({ ...form, asset_class: e.target.value as InvestmentAssetClass })
              }
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="us_equity">US Equities</option>
              <option value="intl_equity">International Equities</option>
              <option value="fixed_income">Fixed Income / Bonds</option>
              <option value="real_estate">Real Estate (REITs)</option>
              <option value="commodities">Commodities &amp; Gold</option>
              <option value="cash">Cash &amp; Stable Value</option>
              <option value="other">Other</option>
            </select>
          </div>
        </div>

        <div>
          <label className="mb-1 block font-medium text-slate-500">Security / Fund Name</label>
          <input
            type="text"
            placeholder="Vanguard S&P 500 ETF"
            value={form.name}
            onChange={(e) => onChange({ ...form, name: e.target.value })}
            className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950"
          />
        </div>

        <div className="grid grid-cols-3 gap-3">
          <div>
            <label className="mb-1 block font-medium text-slate-500">Shares</label>
            <input
              type="number"
              step="any"
              value={form.quantity}
              onChange={(e) => onChange({ ...form, quantity: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Share Price ($)</label>
            <MoneyInput
              valueCents={form.price_cents}
              onChangeCents={(v) => onChange({ ...form, price_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Market Value ($)</label>
            <MoneyInput
              valueCents={form.market_value_cents}
              onChangeCents={(v) => onChange({ ...form, market_value_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 flex items-center gap-1.5 font-medium text-slate-500">
              <input
                type="checkbox"
                checked={form.has_cost_basis}
                onChange={(e) => onChange({ ...form, has_cost_basis: e.target.checked })}
                className="accent-indigo-600"
              />
              Cost Basis ($)
            </label>
            <MoneyInput
              valueCents={form.cost_basis_cents}
              disabled={!form.has_cost_basis}
              onChangeCents={(v) => onChange({ ...form, cost_basis_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950 disabled:opacity-40"
            />
          </div>
          <div>
            <label className="mb-1 flex items-center gap-1.5 font-medium text-slate-500">
              <input
                type="checkbox"
                checked={form.has_income}
                onChange={(e) => onChange({ ...form, has_income: e.target.checked })}
                className="accent-indigo-600"
              />
              Est. Annual Dividends ($)
            </label>
            <MoneyInput
              valueCents={form.est_annual_income_cents}
              disabled={!form.has_income}
              onChangeCents={(v) => onChange({ ...form, est_annual_income_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950 disabled:opacity-40"
            />
          </div>
        </div>

        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-slate-300 px-4 py-2 font-semibold text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving}
            className="rounded-xl bg-indigo-600 px-4 py-2 font-semibold text-white hover:bg-indigo-500 disabled:opacity-60"
          >
            {saving ? 'Saving...' : form.id ? 'Update Holding' : 'Save Holding'}
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function InvestmentStatementModal({
  open,
  form,
  accounts,
  saving,
  error,
  onChange,
  onClose,
  onSubmit,
}: {
  open: boolean;
  form: StatementFormState;
  accounts: Account[];
  saving: boolean;
  error: string | null;
  onChange: (next: StatementFormState) => void;
  onClose: () => void;
  onSubmit: (e: React.FormEvent) => void;
}) {
  return (
    <Modal open={open} title="Log Investment / Retirement Statement" onClose={onClose}>
      <form onSubmit={onSubmit} className="space-y-3.5 text-xs">
        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-rose-400">
            {error}
          </div>
        )}

        <div className="grid grid-cols-3 gap-3">
          <div className="col-span-3 sm:col-span-1">
            <label className="mb-1 block font-medium text-slate-500">Account</label>
            <select
              value={form.account_id}
              onChange={(e) => onChange({ ...form, account_id: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950"
            >
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Period Start</label>
            <input
              type="date"
              value={form.period_start}
              onChange={(e) => onChange({ ...form, period_start: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Statement End Date</label>
            <input
              type="date"
              required
              value={form.statement_date}
              onChange={(e) => onChange({ ...form, statement_date: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <div>
            <label className="mb-1 block font-medium text-slate-500">Beginning Balance</label>
            <MoneyInput
              valueCents={form.beginning_balance_cents}
              onChangeCents={(v) => onChange({ ...form, beginning_balance_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Ending Balance</label>
            <MoneyInput
              valueCents={form.ending_balance_cents}
              onChangeCents={(v) => onChange({ ...form, ending_balance_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Cash / Margin Bal.</label>
            <MoneyInput
              valueCents={form.cash_balance_cents}
              onChangeCents={(v) => onChange({ ...form, cash_balance_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block font-medium text-slate-500">Your Contributions (Period)</label>
            <MoneyInput
              valueCents={form.employee_contributions_cents}
              onChangeCents={(v) => onChange({ ...form, employee_contributions_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Employer Match (Period)</label>
            <MoneyInput
              valueCents={form.employer_contributions_cents}
              onChangeCents={(v) => onChange({ ...form, employer_contributions_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Dividends &amp; Interest (Period)</label>
            <MoneyInput
              valueCents={form.dividends_cents}
              onChangeCents={(v) => onChange({ ...form, dividends_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">Market Gain / Loss (Period)</label>
            <MoneyInput
              valueCents={form.gain_loss_cents}
              onChangeCents={(v) => onChange({ ...form, gain_loss_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">YTD Your Contributions</label>
            <MoneyInput
              valueCents={form.ytd_employee_contributions_cents}
              onChangeCents={(v) => onChange({ ...form, ytd_employee_contributions_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 block font-medium text-slate-500">YTD Employer Match</label>
            <MoneyInput
              valueCents={form.ytd_employer_contributions_cents}
              onChangeCents={(v) => onChange({ ...form, ytd_employer_contributions_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block font-medium text-slate-500">Fees / Margin Interest</label>
            <MoneyInput
              valueCents={form.fees_cents}
              onChangeCents={(v) => onChange({ ...form, fees_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label className="mb-1 flex items-center gap-1.5 font-medium text-slate-500">
              <input
                type="checkbox"
                checked={form.has_vested}
                onChange={(e) => onChange({ ...form, has_vested: e.target.checked })}
                className="accent-indigo-600"
              />
              Vested Balance (401k)
            </label>
            <MoneyInput
              valueCents={form.vested_balance_cents}
              disabled={!form.has_vested}
              onChangeCents={(v) => onChange({ ...form, vested_balance_cents: v })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num dark:border-slate-700 dark:bg-slate-950 disabled:opacity-40"
            />
          </div>
        </div>

        <label className="flex cursor-pointer items-center gap-2 text-slate-600 dark:text-slate-300">
          <input
            type="checkbox"
            checked={form.update_balance_snapshot}
            onChange={(e) => onChange({ ...form, update_balance_snapshot: e.target.checked })}
            className="accent-indigo-600"
          />
          <span>Also record Net Worth balance snapshot for this account</span>
        </label>

        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-slate-300 px-4 py-2 font-semibold text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving}
            className="rounded-xl bg-indigo-600 px-4 py-2 font-semibold text-white hover:bg-indigo-500 disabled:opacity-60"
          >
            {saving ? 'Saving...' : 'Save Statement'}
          </button>
        </div>
      </form>
    </Modal>
  );
}
