import { RotateCcw, Search, X } from 'lucide-react';
import { formatMoney, formatMonthLabel } from '../../lib/format';
import type { Account, Category, TransactionSortBy } from '../../lib/types';
import { NullableMoneyInput } from '../MoneyInput';
import type { TxFilterAction, TxFilterState } from './filters';

interface TransactionFilterBarProps {
  filters: TxFilterState;
  accounts: Account[];
  categories: Category[];
  hasActiveFilters: boolean;
  dispatch: (action: TxFilterAction) => void;
  onResetAll: () => void;
}

export function TransactionFilterBar({
  filters,
  accounts,
  categories,
  hasActiveFilters,
  dispatch,
  onResetAll,
}: TransactionFilterBarProps) {
  const selectedCategoryName =
    filters.categoryId === '__uncategorized__'
      ? 'Uncategorized (No Category)'
      : categories.find((c) => c.id === filters.categoryId)?.name;
  const selectedAccountName = accounts.find((a) => a.id === filters.accountId)?.name;

  return (
    <div className="space-y-3 rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80">
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-400" />
          <input
            type="text"
            placeholder={
              filters.searchRegex
                ? 'Regex (e.g. Walmart\\+ Member|WMT Plus)...'
                : 'Search merchant or description...'
            }
            value={filters.search}
            onChange={(e) => dispatch({ type: 'SET', patch: { search: e.target.value } })}
            className={`w-full rounded-xl border border-slate-200 bg-slate-50 py-2 pl-9 pr-11 text-xs outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 ${
              filters.searchRegex ? 'font-mono' : ''
            }`}
          />
          <button
            type="button"
            onClick={() =>
              dispatch({ type: 'SET', patch: { searchRegex: !filters.searchRegex } })
            }
            title={
              filters.searchRegex
                ? 'Regex search enabled (click to switch to plain text)'
                : 'Enable regex search'
            }
            className={`absolute right-1.5 top-1.5 rounded-lg px-1.5 py-0.5 font-mono text-[10px] font-bold transition ${
              filters.searchRegex
                ? 'bg-indigo-600 text-white'
                : 'text-slate-400 hover:bg-slate-200 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200'
            }`}
          >
            .*
          </button>
        </div>
        <select
          value={filters.accountId}
          onChange={(e) => dispatch({ type: 'SET', patch: { accountId: e.target.value } })}
          className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="">All Accounts</option>
          {accounts.map((a) => (
            <option key={a.id} value={a.id}>
              {a.name}
            </option>
          ))}
        </select>
        <select
          value={filters.categoryId}
          onChange={(e) => dispatch({ type: 'SET', patch: { categoryId: e.target.value } })}
          className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="">All Categories</option>
          <option value="__uncategorized__">Uncategorized (No Category)</option>
          {categories.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
        <select
          value={filters.direction}
          onChange={(e) =>
            dispatch({
              type: 'SET',
              patch: { direction: e.target.value as 'all' | 'expense' | 'income' },
            })
          }
          className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="all">All Cashflow (In &amp; Out)</option>
          <option value="expense">Expenses Only (-)</option>
          <option value="income">Income &amp; Refunds Only (+)</option>
        </select>
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <div className="flex items-center gap-1.5 text-xs">
          <span className="text-slate-500">Month</span>
          <input
            type="month"
            value={filters.month}
            onChange={(e) => dispatch({ type: 'SET_MONTH', month: e.target.value })}
            className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
          />
        </div>

        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          <span className="text-slate-500">Range</span>
          <input
            type="date"
            aria-label="From date"
            value={filters.fromDate}
            onChange={(e) => dispatch({ type: 'SET_DATE_RANGE', fromDate: e.target.value })}
            className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-950"
          />
          <span className="text-slate-400">to</span>
          <input
            type="date"
            aria-label="To date"
            value={filters.toDate}
            onChange={(e) => dispatch({ type: 'SET_DATE_RANGE', toDate: e.target.value })}
            className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-950"
          />
        </div>

        <div className="flex items-center gap-1.5 text-xs">
          <span className="text-slate-500">Amt ($)</span>
          <NullableMoneyInput
            valueCents={filters.minAmountCents}
            onChangeCents={(cents) =>
              dispatch({
                type: 'SET',
                patch: { minAmountCents: cents !== null ? Math.abs(cents) : null },
              })
            }
            placeholder="Min"
            aria-label="Minimum amount"
            className="w-20 rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-950"
          />
          <span className="text-slate-400">–</span>
          <NullableMoneyInput
            valueCents={filters.maxAmountCents}
            onChangeCents={(cents) =>
              dispatch({
                type: 'SET',
                patch: { maxAmountCents: cents !== null ? Math.abs(cents) : null },
              })
            }
            placeholder="Max"
            aria-label="Maximum amount"
            className="w-20 rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-950"
          />
        </div>

        <select
          aria-label="Filter by source document"
          value={filters.hasDocument}
          onChange={(e) =>
            dispatch({
              type: 'SET',
              patch: { hasDocument: e.target.value as 'all' | 'yes' | 'no' },
            })
          }
          className={`rounded-xl border px-2.5 py-1.5 text-xs ${
            filters.hasDocument === 'no'
              ? 'border-amber-500/50 bg-amber-500/10 font-semibold text-amber-700 dark:text-amber-300'
              : 'border-slate-200 bg-slate-50 dark:border-slate-700 dark:bg-slate-950'
          }`}
        >
          <option value="all">All Sources</option>
          <option value="yes">Has Source Doc</option>
          <option value="no">No Source Doc</option>
        </select>

        <select
          aria-label="Sort transactions"
          value={filters.sortBy}
          onChange={(e) =>
            dispatch({ type: 'SET', patch: { sortBy: e.target.value as TransactionSortBy } })
          }
          className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="date_desc">Newest First</option>
          <option value="date_asc">Oldest First</option>
          <option value="amount_desc">Largest Amount</option>
          <option value="amount_asc">Smallest Amount</option>
        </select>

        <label className="flex items-center gap-2 px-1 text-xs text-slate-600 dark:text-slate-300">
          <input
            type="checkbox"
            checked={filters.includeTransfers}
            onChange={(e) =>
              dispatch({ type: 'SET', patch: { includeTransfers: e.target.checked } })
            }
          />
          Show Transfers / CC Payments
        </label>

        {hasActiveFilters && (
          <button
            type="button"
            onClick={onResetAll}
            className="ml-auto inline-flex items-center gap-1 rounded-xl border border-slate-200 px-2.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            <RotateCcw className="h-3 w-3" />
            Reset Filters
          </button>
        )}
      </div>

      {/* Active Filter Chips */}
      {hasActiveFilters && (
        <div className="flex flex-wrap items-center gap-1.5 border-t border-slate-200/70 pt-2.5 text-[11px] dark:border-slate-800">
          <span className="mr-1 text-slate-500">Active:</span>
          {selectedCategoryName && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { categoryId: '' } })}
              className="inline-flex items-center gap-1 rounded-full bg-indigo-500/15 px-2.5 py-0.5 font-medium text-indigo-600 hover:bg-indigo-500/25 dark:text-indigo-300"
            >
              Category: {selectedCategoryName}
              <X className="h-3 w-3" />
            </button>
          )}
          {filters.merchant && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { merchant: '' } })}
              className="inline-flex items-center gap-1 rounded-full bg-indigo-500/15 px-2.5 py-0.5 font-medium text-indigo-600 hover:bg-indigo-500/25 dark:text-indigo-300"
            >
              Merchant: {filters.merchant}
              <X className="h-3 w-3" />
            </button>
          )}
          {selectedAccountName && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { accountId: '' } })}
              className="inline-flex items-center gap-1 rounded-full bg-sky-500/15 px-2.5 py-0.5 font-medium text-sky-600 hover:bg-sky-500/25 dark:text-sky-300"
            >
              Account: {selectedAccountName}
              <X className="h-3 w-3" />
            </button>
          )}
          {filters.month && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET_MONTH', month: '' })}
              className="inline-flex items-center gap-1 rounded-full bg-slate-500/15 px-2.5 py-0.5 font-medium text-slate-700 hover:bg-slate-500/25 dark:text-slate-300"
            >
              Month: {formatMonthLabel(filters.month)}
              <X className="h-3 w-3" />
            </button>
          )}
          {(filters.fromDate || filters.toDate) && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET_DATE_RANGE', fromDate: '', toDate: '' })}
              className="inline-flex items-center gap-1 rounded-full bg-slate-500/15 px-2.5 py-0.5 font-mono-num font-medium text-slate-700 hover:bg-slate-500/25 dark:text-slate-300"
            >
              {filters.fromDate || '…'} → {filters.toDate || '…'}
              <X className="h-3 w-3" />
            </button>
          )}
          {filters.hasDocument !== 'all' && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { hasDocument: 'all' } })}
              className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 font-medium ${
                filters.hasDocument === 'no'
                  ? 'bg-amber-500/15 text-amber-700 hover:bg-amber-500/25 dark:text-amber-300'
                  : 'bg-indigo-500/15 text-indigo-600 hover:bg-indigo-500/25 dark:text-indigo-300'
              }`}
            >
              {filters.hasDocument === 'no' ? 'Source: No document' : 'Source: Has document'}
              <X className="h-3 w-3" />
            </button>
          )}
          {filters.direction !== 'all' && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { direction: 'all' } })}
              className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 font-medium ${
                filters.direction === 'expense'
                  ? 'bg-rose-500/15 text-rose-600 hover:bg-rose-500/25 dark:text-rose-300'
                  : 'bg-emerald-500/15 text-emerald-600 hover:bg-emerald-500/25 dark:text-emerald-300'
              }`}
            >
              {filters.direction === 'expense' ? 'Expenses only' : 'Income only'}
              <X className="h-3 w-3" />
            </button>
          )}
          {!filters.includeTransfers && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { includeTransfers: true } })}
              className="inline-flex items-center gap-1 rounded-full bg-slate-500/15 px-2.5 py-0.5 font-medium text-slate-600 hover:bg-slate-500/25 dark:text-slate-300"
            >
              Transfers hidden
              <X className="h-3 w-3" />
            </button>
          )}
          {!filters.includeExcluded && (
            <button
              type="button"
              onClick={() => dispatch({ type: 'SET', patch: { includeExcluded: true } })}
              className="inline-flex items-center gap-1 rounded-full bg-slate-500/15 px-2.5 py-0.5 font-medium text-slate-600 hover:bg-slate-500/25 dark:text-slate-300"
            >
              Excluded items hidden
              <X className="h-3 w-3" />
            </button>
          )}
          {(filters.minAmountCents !== null || filters.maxAmountCents !== null) && (
            <button
              type="button"
              onClick={() =>
                dispatch({ type: 'SET', patch: { minAmountCents: null, maxAmountCents: null } })
              }
              className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2.5 py-0.5 font-mono-num font-medium text-amber-600 hover:bg-amber-500/25 dark:text-amber-300"
            >
              Amount: {filters.minAmountCents !== null ? formatMoney(filters.minAmountCents) : '$0'}{' '}
              – {filters.maxAmountCents !== null ? formatMoney(filters.maxAmountCents) : '∞'}
              <X className="h-3 w-3" />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
