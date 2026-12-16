import { Plus } from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type { Account, StagedMortgage } from '../../lib/types';
import { MoneyInput, ScaledDecimalInput } from '../MoneyInput';

const MORTGAGE_MONEY_FIELDS = [
  ['Monthly Payment ($)', 'payment_due_cents'],
  ['Principal ($)', 'principal_due_cents'],
  ['Interest ($)', 'interest_due_cents'],
  ['Escrow ($)', 'escrow_due_cents'],
  ['YTD Principal ($)', 'ytd_principal_cents'],
  ['YTD Interest ($)', 'ytd_interest_cents'],
  ['YTD Escrow ($)', 'ytd_escrow_cents'],
] as const;

interface StagedMortgageEditorProps {
  mortgage: StagedMortgage;
  suggestedAccountName?: string | null;
  accounts: Account[];
  selectedAccountId: string;
  recordBalance: boolean;
  creatingAccount: boolean;
  onSelectAccount: (accountId: string) => void;
  onQuickCreateAccount: () => void;
  onToggleRecordBalance: (checked: boolean) => void;
  onChangeMortgage: (next: StagedMortgage, syncStatementDate?: string, syncBalance?: number) => void;
}

export function StagedMortgageEditor({
  mortgage,
  suggestedAccountName,
  accounts,
  selectedAccountId,
  recordBalance,
  creatingAccount,
  onSelectAccount,
  onQuickCreateAccount,
  onToggleRecordBalance,
  onChangeMortgage,
}: StagedMortgageEditorProps) {
  return (
    <div className="space-y-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-950">
      <div className="grid gap-3 sm:grid-cols-3">
        <div>
          <label className="mb-1 block text-[11px] font-medium text-slate-500">
            Mortgage Liability Account
          </label>
          <select
            value={selectedAccountId}
            onChange={(e) => onSelectAccount(e.target.value)}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="">Select mortgage account...</option>
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} {a.last_four ? `(••${a.last_four})` : ''}
              </option>
            ))}
          </select>
          {!selectedAccountId && suggestedAccountName && (
            <button
              type="button"
              onClick={onQuickCreateAccount}
              disabled={creatingAccount}
              className="mt-1.5 inline-flex w-full items-center justify-center gap-1 rounded-lg bg-indigo-600/15 px-2 py-1 text-[11px] font-semibold text-indigo-400 hover:bg-indigo-600/25"
            >
              <Plus className="h-3 w-3" />
              {creatingAccount ? 'Creating...' : `Create "${suggestedAccountName}"`}
            </button>
          )}
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Servicer</label>
          <input
            type="text"
            value={mortgage.servicer}
            onChange={(e) => onChangeMortgage({ ...mortgage, servicer: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Statement Date</label>
          <input
            type="date"
            value={mortgage.statement_date}
            onChange={(e) =>
              onChangeMortgage(
                { ...mortgage, statement_date: e.target.value },
                e.target.value,
                undefined
              )
            }
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-3">
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">
            Unpaid Principal Balance ($)
          </label>
          <MoneyInput
            valueCents={mortgage.unpaid_principal_cents}
            onChangeCents={(c) =>
              onChangeMortgage({ ...mortgage, unpaid_principal_cents: c }, undefined, c)
            }
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs font-semibold dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Escrow Balance ($)</label>
          <MoneyInput
            valueCents={mortgage.escrow_balance_cents}
            onChangeCents={(cents) => onChangeMortgage({ ...mortgage, escrow_balance_cents: cents })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Interest Rate (%)</label>
          <ScaledDecimalInput
            value={mortgage.interest_rate_millipct}
            scale={1000}
            decimals={3}
            placeholder="0.000"
            onChange={(millipct) =>
              onChangeMortgage({ ...mortgage, interest_rate_millipct: millipct ?? 0 })
            }
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
      </div>

      <div className="grid gap-3 border-t border-slate-200 pt-3 dark:border-slate-800 sm:grid-cols-4">
        {MORTGAGE_MONEY_FIELDS.map(([label, field]) => (
          <div key={field}>
            <label className="mb-1 block text-[11px] text-slate-500">{label}</label>
            <MoneyInput
              valueCents={mortgage[field]}
              onChangeCents={(cents) => onChangeMortgage({ ...mortgage, [field]: cents })}
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
            />
          </div>
        ))}
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Due Date</label>
          <input
            type="date"
            value={mortgage.due_date ?? ''}
            onChange={(e) => onChangeMortgage({ ...mortgage, due_date: e.target.value || null })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
      </div>

      <label className="flex items-center gap-2 text-xs text-slate-500 dark:text-slate-300">
        <input
          type="checkbox"
          checked={recordBalance}
          onChange={(e) => onToggleRecordBalance(e.target.checked)}
        />
        Also update Mortgage Liability Net Worth balance to{' '}
        {formatMoney(mortgage.unpaid_principal_cents)}
      </label>
    </div>
  );
}
