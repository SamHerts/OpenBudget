import React, { useEffect, useState } from 'react';
import { Sparkles } from 'lucide-react';
import { api } from '../../lib/api';
import { todayDateKey } from '../../lib/format';
import type { Account, Category, ClassificationResult } from '../../lib/types';
import { Modal } from '../Modal';
import { MoneyInput } from '../MoneyInput';

interface AddTransactionModalProps {
  open: boolean;
  accounts: Account[];
  categories: Category[];
  onClose: () => void;
  onCreated: () => Promise<void>;
}

export function AddTransactionModal({
  open,
  accounts,
  categories,
  onClose,
  onCreated,
}: AddTransactionModalProps) {
  const [liveClass, setLiveClass] = useState<ClassificationResult | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState(() => ({
    account_id: accounts[0]?.id ?? '',
    tx_date: todayDateKey(),
    merchant: '',
    amount_cents: 0,
    is_expense: true,
    category_id: '',
    is_transfer: false,
    notes: '',
  }));

  useEffect(() => {
    if (accounts.length > 0 && !form.account_id) {
      setForm((f) => ({ ...f, account_id: accounts[0].id }));
    }
  }, [accounts, form.account_id]);

  // Live auto-classification as user describes a new manual purchase
  useEffect(() => {
    if (!open) return;
    const desc = form.notes.trim();
    const merc = form.merchant.trim();
    if (!desc && !merc) {
      setLiveClass(null);
      return;
    }
    const timer = window.setTimeout(async () => {
      try {
        const res = await api.classifyPurchase({
          description: desc,
          merchant: merc,
          amount_cents: form.amount_cents || undefined,
        });
        setLiveClass(res);
        if (!form.category_id && res.is_transfer) {
          setForm((f) => ({ ...f, is_transfer: true }));
        }
      } catch {
        // ignore transient classification errors
      }
    }, 180);
    return () => window.clearTimeout(timer);
  }, [open, form.notes, form.merchant, form.amount_cents, form.category_id]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!form.account_id) {
      setError('Please select an account.');
      return;
    }
    setSubmitting(true);
    setError(null);
    try {
      const rawCents = Math.abs(form.amount_cents);
      const signedCents = form.is_expense ? -rawCents : rawCents;
      await api.createTransaction({
        account_id: form.account_id,
        tx_date: form.tx_date,
        merchant: form.merchant || form.notes,
        amount_cents: signedCents,
        category_id: form.category_id || liveClass?.category_id || null,
        is_transfer: form.is_transfer || (liveClass?.is_transfer ?? false),
        notes: form.notes,
      });
      setLiveClass(null);
      setForm((f) => ({
        ...f,
        merchant: '',
        amount_cents: 0,
        category_id: '',
        is_transfer: false,
        notes: '',
      }));
      onClose();
      await onCreated();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to save transaction');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Add Transaction"
      subtitle="Just describe what the purchase was—the category is determined automatically."
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
            {error}
          </div>
        )}
        <div>
          <label className="mb-1 block text-xs font-medium text-indigo-400">
            What was this purchase? *
          </label>
          <input
            type="text"
            required
            autoFocus
            placeholder="e.g. weekly groceries, water bill, car payment, dinner with friends..."
            value={form.notes}
            onChange={(e) => setForm({ ...form, notes: e.target.value, category_id: '' })}
            className="w-full rounded-xl border border-indigo-500/50 bg-slate-50 px-3.5 py-2.5 text-sm text-slate-900 outline-none focus:border-indigo-400 dark:bg-slate-950 dark:text-slate-100"
          />

          {liveClass && (
            <div className="mt-2 flex flex-wrap items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/80 px-3 py-2 text-xs">
              <Sparkles className="h-3.5 w-3.5 shrink-0 text-indigo-400" />
              {liveClass.category_name ? (
                <>
                  <span className="text-slate-400">Auto-bucket:</span>
                  <span className="inline-flex items-center gap-1.5 rounded-full bg-indigo-500/15 px-2.5 py-0.5 font-semibold text-indigo-300">
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: liveClass.category_color ?? '#6366f1' }}
                    />
                    {form.category_id
                      ? categories.find((c) => c.id === form.category_id)?.name
                      : liveClass.category_name}
                  </span>
                  <span className="text-[11px] text-slate-500">
                    ({Math.round(liveClass.confidence * 100)}% • {liveClass.reason})
                  </span>
                  {liveClass.alternatives.length > 0 && (
                    <div className="mt-1 flex w-full flex-wrap items-center gap-1.5 text-[11px]">
                      <span className="text-slate-500">Or:</span>
                      {liveClass.alternatives.map((alt) => (
                        <button
                          key={alt.category_id}
                          type="button"
                          onClick={() => setForm({ ...form, category_id: alt.category_id })}
                          className={`rounded-full border px-2 py-0.5 transition ${
                            form.category_id === alt.category_id
                              ? 'border-indigo-500 bg-indigo-500/20 text-indigo-300'
                              : 'border-slate-700 text-slate-400 hover:border-slate-500'
                          }`}
                        >
                          {alt.category_name}
                        </button>
                      ))}
                    </div>
                  )}
                </>
              ) : (
                <span className="text-slate-500">{liveClass.reason}</span>
              )}
            </div>
          )}
        </div>

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">
              Merchant (optional)
            </label>
            <input
              type="text"
              placeholder="Trader Joe's"
              value={form.merchant}
              onChange={(e) => setForm({ ...form, merchant: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">Amount ($) *</label>
            <MoneyInput
              valueCents={form.amount_cents}
              onChangeCents={(cents) => setForm({ ...form, amount_cents: Math.abs(cents) })}
              placeholder="64.50"
              aria-label="Transaction amount"
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono-num text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
        </div>

        <div className="grid gap-3 sm:grid-cols-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">Account</label>
            <select
              required
              value={form.account_id}
              onChange={(e) => setForm({ ...form, account_id: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            >
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">Date</label>
            <input
              type="date"
              required
              value={form.tx_date}
              onChange={(e) => setForm({ ...form, tx_date: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-slate-400">Direction</label>
            <select
              value={form.is_expense ? 'expense' : 'income'}
              onChange={(e) => setForm({ ...form, is_expense: e.target.value === 'expense' })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            >
              <option value="expense">Expense (-)</option>
              <option value="income">Income / Refund (+)</option>
            </select>
          </div>
        </div>

        <label className="flex items-center gap-2 text-xs">
          <input
            type="checkbox"
            checked={form.is_transfer}
            onChange={(e) => setForm({ ...form, is_transfer: e.target.checked })}
          />
          Internal Transfer / Credit Card Payment (exclude from spending)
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
            disabled={submitting}
            className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            {submitting ? 'Saving...' : 'Save Transaction'}
          </button>
        </div>
      </form>
    </Modal>
  );
}
