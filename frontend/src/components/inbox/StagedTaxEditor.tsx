import type { BillStatusItem, StagedBill, StagedTaxReturn, StagedW2 } from '../../lib/types';
import { IntegerInput, MoneyInput } from '../MoneyInput';

const W2_FIELDS = [
  ['Box 1 — Wages ($)', 'box1_wages_cents'],
  ['Box 2 — Fed Tax Withheld ($)', 'box2_fed_tax_cents'],
  ['Box 3 — SS Wages ($)', 'box3_ss_wages_cents'],
  ['Box 4 — SS Tax ($)', 'box4_ss_tax_cents'],
  ['Box 5 — Medicare Wages ($)', 'box5_medicare_wages_cents'],
  ['Box 6 — Medicare Tax ($)', 'box6_medicare_tax_cents'],
  ['Box 12 D — Trad 401(k) ($)', 'box12_401k_trad_cents'],
  ['Box 12 AA — Roth 401(k) ($)', 'box12_401k_roth_cents'],
  ['Box 12 W — HSA ($)', 'box12_hsa_cents'],
  ['Box 12 DD — Health Cov. ($)', 'box12_health_cents'],
  ['Box 16 — State Wages ($)', 'box16_state_wages_cents'],
  ['Box 17 — State Tax ($)', 'box17_state_tax_cents'],
] as const;

const TAX_RETURN_FIELDS = [
  ['Line 9 — Total Income ($)', 'total_income_cents'],
  ['Line 11 / 11a — AGI ($)', 'agi_cents'],
  ['Line 12 / 12e — Deductions ($)', 'deduction_cents'],
  ['Line 15 — Taxable Income ($)', 'taxable_income_cents'],
  ['Line 24 — Total Federal Tax ($)', 'total_tax_cents'],
  ['Line 33 — Total Payments ($)', 'total_payments_cents'],
  ['Line 34 — Refund ($)', 'refund_cents'],
  ['Line 37 — Amount Owed ($)', 'amount_owed_cents'],
  ['State Tax Paid ($)', 'state_tax_cents'],
] as const;

export function StagedW2Editor({
  w2,
  onChange,
}: {
  w2: StagedW2;
  onChange: (next: StagedW2) => void;
}) {
  return (
    <div className="space-y-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-950">
      <div className="grid gap-3 sm:grid-cols-3">
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Tax Year</label>
          <IntegerInput
            value={w2.tax_year}
            min={1990}
            max={2100}
            onChange={(tax_year) => onChange({ ...w2, tax_year })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div className="sm:col-span-2">
          <label className="mb-1 block text-[11px] text-slate-500">Employer</label>
          <input
            type="text"
            value={w2.employer}
            onChange={(e) => onChange({ ...w2, employer: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
      </div>
      <div className="grid gap-3 sm:grid-cols-3">
        {W2_FIELDS.map(([label, field]) => (
          <div key={field}>
            <label className="mb-1 block text-[11px] text-slate-500">{label}</label>
            <MoneyInput
              valueCents={w2[field]}
              onChangeCents={(cents) => onChange({ ...w2, [field]: cents })}
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
            />
          </div>
        ))}
      </div>
    </div>
  );
}

export function StagedTaxReturnEditor({
  taxReturn,
  onChange,
}: {
  taxReturn: StagedTaxReturn;
  onChange: (next: StagedTaxReturn) => void;
}) {
  return (
    <div className="space-y-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-950">
      <div className="grid gap-3 sm:grid-cols-3">
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Tax Year</label>
          <IntegerInput
            value={taxReturn.tax_year}
            min={1990}
            max={2100}
            onChange={(tax_year) => onChange({ ...taxReturn, tax_year })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Filing Status</label>
          <select
            value={taxReturn.filing_status}
            onChange={(e) => onChange({ ...taxReturn, filing_status: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="married_filing_jointly">Married Filing Jointly</option>
            <option value="single">Single</option>
            <option value="married_filing_separately">Married Filing Separately</option>
            <option value="head_of_household">Head of Household</option>
          </select>
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Deduction Type</label>
          <select
            value={taxReturn.deduction_type}
            onChange={(e) => onChange({ ...taxReturn, deduction_type: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="standard">Standard Deduction</option>
            <option value="itemized">Itemized (Schedule A)</option>
          </select>
        </div>
      </div>
      <div className="grid gap-3 sm:grid-cols-3">
        {TAX_RETURN_FIELDS.map(([label, field]) => (
          <div key={field}>
            <label className="mb-1 block text-[11px] text-slate-500">{label}</label>
            <MoneyInput
              valueCents={taxReturn[field]}
              onChangeCents={(cents) => onChange({ ...taxReturn, [field]: cents })}
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
            />
          </div>
        ))}
      </div>
      {taxReturn.agi_cents > 0 && (
        <div className="text-xs font-semibold text-indigo-400">
          Effective Federal Tax Rate:{' '}
          {((taxReturn.total_tax_cents / taxReturn.agi_cents) * 100).toFixed(2)}%
        </div>
      )}
    </div>
  );
}

export function StagedBillEditor({
  bill,
  bills,
  onChange,
}: {
  bill: StagedBill;
  bills: BillStatusItem[];
  onChange: (next: StagedBill) => void;
}) {
  return (
    <div className="space-y-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-950">
      <div className="grid gap-3 sm:grid-cols-2">
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Vendor</label>
          <input
            type="text"
            value={bill.vendor}
            onChange={(e) => onChange({ ...bill, vendor: e.target.value })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Amount Due ($)</label>
          <MoneyInput
            valueCents={bill.amount_due_cents}
            onChangeCents={(cents) => onChange({ ...bill, amount_due_cents: cents })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Due Date</label>
          <input
            type="date"
            value={bill.due_date ?? ''}
            onChange={(e) =>
              onChange({
                ...bill,
                due_date: e.target.value || null,
                billing_month: e.target.value ? e.target.value.slice(0, 7) : null,
              })
            }
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] text-slate-500">Link to Recurring Bill</label>
          <select
            value={bill.matched_bill_id ?? ''}
            onChange={(e) => onChange({ ...bill, matched_bill_id: e.target.value || null })}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="">Archive only (don&apos;t link)</option>
            {bills.map((b) => (
              <option key={b.bill.id} value={b.bill.id}>
                {b.bill.name}
              </option>
            ))}
          </select>
        </div>
      </div>
      <label className="flex items-center gap-2 text-xs">
        <input
          type="checkbox"
          checked={bill.mark_paid}
          onChange={(e) => onChange({ ...bill, mark_paid: e.target.checked })}
        />
        Mark this billing cycle as Paid
      </label>
    </div>
  );
}
