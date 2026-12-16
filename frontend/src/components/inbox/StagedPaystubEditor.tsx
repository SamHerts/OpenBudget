import type { Account, StagedPaystub } from '../../lib/types';
import { MoneyInput } from '../MoneyInput';

const PAYSTUB_FIELDS = [
  ['Gross Pay ($)', 'gross_pay_cents'],
  ['Net Take-Home ($)', 'net_pay_cents'],
  ['Federal Tax ($)', 'federal_tax_cents'],
  ['State Tax ($)', 'state_tax_cents'],
  ['Social Security ($)', 'fica_tax_cents'],
  ['Medicare ($)', 'medicare_tax_cents'],
  ['401(k) / Roth Plan ($)', 'retirement_401k_cents'],
  ['HSA Contrib ($)', 'hsa_cents'],
  ['Health / Dental ($)', 'health_insurance_cents'],
  ['Other Pre-Tax / Pension ($)', 'other_pretax_cents'],
  ['Post-Tax Deductions ($)', 'post_tax_deductions_cents'],
  ['Employer Match / HSA ER ($)', 'employer_match_cents'],
] as const;

interface StagedPaystubEditorProps {
  paystub: StagedPaystub;
  accounts: Account[];
  depositAccountId: string;
  createPaystubTx: boolean;
  onChangePaystub: (next: StagedPaystub) => void;
  onChangeDepositAccount: (id: string) => void;
  onToggleCreatePaystubTx: (checked: boolean) => void;
}

export function StagedPaystubEditor({
  paystub,
  accounts,
  depositAccountId,
  createPaystubTx,
  onChangePaystub,
  onChangeDepositAccount,
  onToggleCreatePaystubTx,
}: StagedPaystubEditorProps) {
  return (
    <div className="space-y-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-950">
      <div className="grid gap-3 sm:grid-cols-2">
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Employer</label>
          <input
            type="text"
            value={paystub.employer}
            onChange={(e) => onChangePaystub({ ...paystub, employer: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Pay Date</label>
          <input
            type="date"
            value={paystub.pay_date}
            onChange={(e) => onChangePaystub({ ...paystub, pay_date: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
      </div>
      <div className="grid gap-3 sm:grid-cols-3">
        {PAYSTUB_FIELDS.map(([label, field]) => (
          <div key={field}>
            <label className="mb-1 block text-[11px] text-slate-500">{label}</label>
            <MoneyInput
              valueCents={paystub[field]}
              onChangeCents={(cents) => onChangePaystub({ ...paystub, [field]: cents })}
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
            />
          </div>
        ))}
      </div>
      <div className="grid gap-3 border-t border-slate-200 pt-3 dark:border-slate-800 sm:grid-cols-2">
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Direct Deposit Account</label>
          <select
            value={depositAccountId}
            onChange={(e) => onChangeDepositAccount(e.target.value)}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="">None</option>
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </div>
        <label className="flex items-center gap-2 self-end pb-1.5 text-xs">
          <input
            type="checkbox"
            checked={createPaystubTx}
            onChange={(e) => onToggleCreatePaystubTx(e.target.checked)}
          />
          Also log Net Pay as an Income transaction
        </label>
      </div>
    </div>
  );
}
