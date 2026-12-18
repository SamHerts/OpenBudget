import React, { useState } from 'react';
import { BadgePercent, CalendarClock } from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type { Account, BillFrequency, Category } from '../../lib/types';
import { Modal } from '../Modal';
import { IntegerInput, MoneyInput } from '../MoneyInput';
import { BillPatternEditor } from './BillPatternEditor';
import {
  describeBillSchedule,
  frequencyMeta,
  normalizeFrequency,
  normalizeVendorMatchType,
  parseIsoParts,
  type BillFormState,
} from './types';

interface BillFormModalProps {
  open: boolean;
  editing: boolean;
  form: BillFormState;
  categories: Category[];
  accounts: Account[];
  submitting: boolean;
  error: string | null;
  onChangeForm: (next: BillFormState) => void;
  onClose: () => void;
  onSubmit: (e: React.FormEvent) => void;
}

export function BillFormModal({
  open,
  editing,
  form,
  categories,
  accounts,
  submitting,
  error,
  onChangeForm,
  onClose,
  onSubmit,
}: BillFormModalProps) {
  const [patternInvalid, setPatternInvalid] = useState(false);
  const freq = normalizeFrequency(form.frequency);
  const meta = frequencyMeta(freq);
  const previewNet = Math.max(0, form.expected_amount_cents - Math.max(0, form.offset_cents));
  const monthlyEq = Math.round(previewNet * meta.monthlyFactor);
  const isMonthly = freq === 'monthly';
  const scheduleSummary = describeBillSchedule(freq, form.due_day, form.anchor_date);
  const selectedAccountName = accounts.find((a) => a.id === form.account_id)?.name;

  const handleFrequencyChange = (nextFreq: BillFrequency) => {
    if (nextFreq === 'monthly') {
      onChangeForm({ ...form, frequency: nextFreq, anchor_date: '' });
      return;
    }
    let anchor = form.anchor_date;
    if (!anchor) {
      const now = new Date();
      const y = now.getFullYear();
      const m = now.getMonth() + 1;
      const lastDay = new Date(y, m, 0).getDate();
      const d = Math.min(Math.max(1, form.due_day || 1), lastDay);
      anchor = `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
    }
    const parts = parseIsoParts(anchor);
    onChangeForm({
      ...form,
      frequency: nextFreq,
      anchor_date: anchor,
      due_day: parts ? parts.d : form.due_day,
    });
  };

  const handleAnchorDateChange = (iso: string) => {
    const parts = parseIsoParts(iso);
    onChangeForm({
      ...form,
      anchor_date: iso,
      due_day: parts ? parts.d : form.due_day,
    });
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={editing ? 'Edit Recurring Bill' : 'Add Recurring Bill'}
      maxWidth="max-w-2xl"
    >
      <form onSubmit={onSubmit} className="space-y-4">
        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
            {error}
          </div>
        )}
        <div>
          <label className="mb-1 block text-xs text-slate-400">Bill Name *</label>
          <input
            type="text"
            required
            placeholder="Walmart+ Membership"
            value={form.name}
            onChange={(e) => onChangeForm({ ...form, name: e.target.value })}
            className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        </div>

        <BillPatternEditor
          open={open}
          billName={form.name}
          vendorPattern={form.vendor_pattern}
          vendorMatchType={normalizeVendorMatchType(form.vendor_match_type)}
          accountId={form.account_id}
          accountName={selectedAccountName}
          expectedAmountCents={form.expected_amount_cents}
          onChangePattern={(vendor_pattern) => onChangeForm({ ...form, vendor_pattern })}
          onChangeMatchType={(vendor_match_type) => onChangeForm({ ...form, vendor_match_type })}
          onApplyGenerated={(vendor_pattern, vendor_match_type) =>
            onChangeForm({ ...form, vendor_pattern, vendor_match_type })
          }
          onValidationChange={setPatternInvalid}
        />

        {/* Amount + Cadence + Due Date / Day */}
        <div className="grid gap-3 sm:grid-cols-3">
          <div>
            <label className="mb-1 block text-xs text-slate-400">
              Expected Gross ({meta.shortUnit}) *
            </label>
            <MoneyInput
              valueCents={form.expected_amount_cents}
              onChangeCents={(cents) => onChangeForm({ ...form, expected_amount_cents: cents })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs text-slate-400">Billing Frequency</label>
            <select
              value={freq}
              onChange={(e) => handleFrequencyChange(normalizeFrequency(e.target.value))}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            >
              <option value="monthly">Monthly</option>
              <option value="quarterly">Quarterly (every 3 mo)</option>
              <option value="semiannual">Semi-Annual (every 6 mo)</option>
              <option value="annual">Annual (yearly)</option>
              <option value="biweekly">Biweekly (every 2 wk)</option>
              <option value="weekly">Weekly</option>
            </select>
          </div>
          {isMonthly ? (
            <div>
              <label className="mb-1 block text-xs text-slate-400">Due Day (1–31)</label>
              <IntegerInput
                value={form.due_day}
                min={1}
                max={31}
                onChange={(due_day) => onChangeForm({ ...form, due_day })}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          ) : (
            <div>
              <label className="mb-1 block text-xs text-slate-400">
                Schedule / Next Due Date
              </label>
              <input
                type="date"
                value={form.anchor_date}
                onChange={(e) => handleAnchorDateChange(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          )}
        </div>

        {/* Live schedule preview */}
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-indigo-500/20 bg-indigo-500/5 px-3 py-2 text-xs">
          <span className="inline-flex items-center gap-1.5 text-slate-600 dark:text-slate-300">
            <CalendarClock className="h-3.5 w-3.5 text-indigo-400" />
            <span className="font-medium">Schedule:</span> {scheduleSummary}
          </span>
          {!isMonthly && previewNet > 0 && (
            <span className="font-mono-num text-[11px] text-indigo-500 dark:text-indigo-300">
              ≈ {formatMoney(monthlyEq)}/mo budget equivalent
            </span>
          )}
        </div>

        {/* Credit Card / Reimbursement Offset section */}
        <div className="space-y-3 rounded-xl border border-emerald-500/25 bg-emerald-500/5 p-3.5">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-emerald-500 dark:text-emerald-400">
              <BadgePercent className="h-3.5 w-3.5" />
              Card Credit / Reimbursement Offset (Optional)
            </span>
            <span className="font-mono-num text-xs text-slate-500 dark:text-slate-300">
              Net:{' '}
              <strong
                className={
                  previewNet === 0
                    ? 'text-emerald-500 dark:text-emerald-400'
                    : 'text-slate-900 dark:text-white'
                }
              >
                {formatMoney(previewNet)}
                {meta.shortUnit}
              </strong>
            </span>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-[11px] text-slate-400">
                Expected Credit Amount ($)
              </label>
              <MoneyInput
                valueCents={form.offset_cents}
                onChangeCents={(cents) =>
                  onChangeForm({ ...form, offset_cents: Math.max(0, cents) })
                }
                className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
            <div>
              <label className="mb-1 block text-[11px] text-slate-400">
                Credit Label (e.g. Amex Digital Credit)
              </label>
              <input
                type="text"
                placeholder="Amex Digital Entertainment Credit"
                value={form.offset_label}
                onChange={(e) => onChangeForm({ ...form, offset_label: e.target.value })}
                className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          </div>
          <div>
            <label className="mb-1 block text-[11px] text-slate-400">
              Auto-Match Credit Statement Pattern (optional)
            </label>
            <input
              type="text"
              placeholder="Platinum Digital Entertainment Credit"
              value={form.offset_pattern}
              onChange={(e) => onChangeForm({ ...form, offset_pattern: e.target.value })}
              className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
            <p className="mt-1 text-[10px] text-slate-500">
              When set, HomeBudget automatically matches incoming card credit rows near each billing
              date to verify your reimbursement posted.
            </p>
          </div>
        </div>

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1 block text-xs text-slate-400">Category</label>
            <select
              value={form.category_id}
              onChange={(e) => onChangeForm({ ...form, category_id: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            >
              <option value="">None</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block text-xs text-slate-400">Paid From Account</label>
            <select
              value={form.account_id}
              onChange={(e) => onChangeForm({ ...form, account_id: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            >
              <option value="">Any Account</option>
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div>
          <label className="mb-1 block text-xs text-slate-400">Notes (optional)</label>
          <input
            type="text"
            placeholder="Account #, renewal details, cancellation reminder..."
            value={form.notes}
            onChange={(e) => onChangeForm({ ...form, notes: e.target.value })}
            className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        </div>

        <label className="flex items-center gap-2 text-xs">
          <input
            type="checkbox"
            checked={form.autopay}
            onChange={(e) => onChangeForm({ ...form, autopay: e.target.checked })}
          />
          Autopay enabled
        </label>

        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting || patternInvalid}
            className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            {submitting ? 'Saving...' : editing ? 'Save Changes' : 'Save Bill'}
          </button>
        </div>
      </form>
    </Modal>
  );
}
