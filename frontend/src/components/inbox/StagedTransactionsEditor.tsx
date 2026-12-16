import { useState } from 'react';
import { Plus } from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type { Account, Category, ParsedDocument } from '../../lib/types';
import { NullableMoneyInput } from '../MoneyInput';

interface StagedTransactionsEditorProps {
  payload: ParsedDocument;
  accounts: Account[];
  categories: Category[];
  selectedAccountId: string;
  recordBalance: boolean;
  creatingAccount: boolean;
  onSelectAccount: (accountId: string) => void;
  onQuickCreateAccount: () => void;
  onToggleRecordBalance: (checked: boolean) => void;
  onChangePayload: (next: ParsedDocument) => void;
  onClassifyRow: (idx: number, description: string) => Promise<void>;
}

export function StagedTransactionsEditor({
  payload,
  accounts,
  categories,
  selectedAccountId,
  recordBalance,
  creatingAccount,
  onSelectAccount,
  onQuickCreateAccount,
  onToggleRecordBalance,
  onChangePayload,
  onClassifyRow,
}: StagedTransactionsEditorProps) {
  const [editingCatRowIdx, setEditingCatRowIdx] = useState<number | null>(null);

  return (
    <>
      <div className="grid gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-950 sm:grid-cols-3">
        <div>
          <label className="mb-1 block text-[11px] font-medium text-slate-500">
            Target Account *
          </label>
          <select
            value={selectedAccountId}
            onChange={(e) => onSelectAccount(e.target.value)}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="">Select account...</option>
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} {a.last_four ? `(••${a.last_four})` : ''}
              </option>
            ))}
          </select>
          {!selectedAccountId && payload.suggested_account_name && (
            <button
              type="button"
              onClick={onQuickCreateAccount}
              disabled={creatingAccount}
              className="mt-1.5 inline-flex w-full items-center justify-center gap-1 rounded-lg bg-indigo-600/15 px-2 py-1 text-[11px] font-semibold text-indigo-400 hover:bg-indigo-600/25"
            >
              <Plus className="h-3 w-3" />
              {creatingAccount ? 'Creating...' : `Create "${payload.suggested_account_name}"`}
            </button>
          )}
        </div>
        <div>
          <label className="mb-1 block text-[11px] font-medium text-slate-500">Statement Date</label>
          <input
            type="date"
            value={payload.statement_date ?? ''}
            onChange={(e) => {
              const nextDate = e.target.value || null;
              onChangePayload({
                ...payload,
                statement_date: nextDate,
                investment_statement: payload.investment_statement
                  ? {
                      ...payload.investment_statement,
                      statement_date: nextDate ?? payload.investment_statement.statement_date,
                    }
                  : payload.investment_statement,
              });
            }}
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
        <div>
          <label className="mb-1 block text-[11px] font-medium text-slate-500">
            Ending Balance ($)
          </label>
          <NullableMoneyInput
            placeholder="Optional snapshot"
            valueCents={payload.ending_balance_cents}
            onChangeCents={(cents) =>
              onChangePayload({
                ...payload,
                ending_balance_cents: cents,
                investment_statement: payload.investment_statement
                  ? {
                      ...payload.investment_statement,
                      ending_balance_cents:
                        cents ?? payload.investment_statement.ending_balance_cents,
                    }
                  : payload.investment_statement,
              })
            }
            className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
          />
        </div>
      </div>

      {payload.ending_balance_cents !== null && (
        <label className="flex items-center gap-2 text-xs text-slate-600 dark:text-slate-300">
          <input
            type="checkbox"
            checked={recordBalance}
            onChange={(e) => onToggleRecordBalance(e.target.checked)}
          />
          Also record ending balance ({formatMoney(payload.ending_balance_cents)}) into Net Worth
          history
        </label>
      )}

      {payload.document_kind === 'balance_statement' && payload.transactions.length === 0 ? (
        <div className="space-y-3">
          <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/5 p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="text-xs font-semibold uppercase tracking-wider text-emerald-400">
                {payload.investment_statement
                  ? 'Investment & Retirement Statement'
                  : 'Net Worth Balance Snapshot'}
              </div>
              {payload.investment_statement && (
                <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-indigo-400">
                  {payload.investment_statement.holdings.length} holding
                  {payload.investment_statement.holdings.length === 1 ? '' : 's'} parsed
                </span>
              )}
            </div>
            <div className="mt-2 font-mono-num text-3xl font-bold text-slate-900 dark:text-white">
              {payload.ending_balance_cents !== null
                ? formatMoney(payload.ending_balance_cents)
                : 'Enter balance above'}
            </div>
            <p className="mt-1.5 text-xs text-slate-500 dark:text-slate-400">
              As of <strong>{payload.statement_date ?? 'unknown date'}</strong>
              {payload.suggested_account_name
                ? ` • Suggested account: ${payload.suggested_account_name}`
                : ''}
              . Committing records this historical balance snapshot
              {payload.investment_statement
                ? ' plus performance metrics & holdings into the Investments & Retirement tab.'
                : ' for your Net Worth chart without cluttering monthly spending.'}
            </p>

            {payload.investment_statement && (
              <div className="mt-4 grid grid-cols-2 gap-2 text-xs sm:grid-cols-4">
                <div className="rounded-lg bg-white/80 p-2.5 dark:bg-slate-950/70">
                  <div className="text-[10px] text-slate-500">Beginning</div>
                  <div className="font-mono-num font-semibold">
                    {formatMoney(payload.investment_statement.beginning_balance_cents)}
                  </div>
                </div>
                <div className="rounded-lg bg-white/80 p-2.5 dark:bg-slate-950/70">
                  <div className="text-[10px] text-slate-500">Your / Employer Contrib.</div>
                  <div className="font-mono-num font-semibold text-indigo-400">
                    {formatMoney(payload.investment_statement.employee_contributions_cents)}
                    {payload.investment_statement.employer_contributions_cents > 0 && (
                      <span className="text-amber-400">
                        {' '}
                        + {formatMoney(payload.investment_statement.employer_contributions_cents)}
                      </span>
                    )}
                  </div>
                </div>
                <div className="rounded-lg bg-white/80 p-2.5 dark:bg-slate-950/70">
                  <div className="text-[10px] text-slate-500">Period Gain / Loss</div>
                  <div
                    className={`font-mono-num font-semibold ${
                      payload.investment_statement.gain_loss_cents >= 0
                        ? 'text-emerald-400'
                        : 'text-rose-400'
                    }`}
                  >
                    {formatMoney(payload.investment_statement.gain_loss_cents, { showSign: true })}
                  </div>
                </div>
                <div className="rounded-lg bg-white/80 p-2.5 dark:bg-slate-950/70">
                  <div className="text-[10px] text-slate-500">
                    {payload.investment_statement.vested_balance_cents !== null
                      ? 'Vested Balance'
                      : 'YTD Dividends'}
                  </div>
                  <div className="font-mono-num font-semibold text-sky-400">
                    {payload.investment_statement.vested_balance_cents !== null
                      ? formatMoney(payload.investment_statement.vested_balance_cents)
                      : formatMoney(payload.investment_statement.ytd_dividends_cents)}
                  </div>
                </div>
              </div>
            )}
          </div>

          {payload.investment_statement && payload.investment_statement.holdings.length > 0 && (
            <div className="max-h-60 overflow-auto rounded-xl border border-slate-200 dark:border-slate-800">
              <table className="w-full text-left text-xs">
                <thead className="sticky top-0 bg-slate-100 text-[10px] uppercase text-slate-500 dark:bg-slate-950">
                  <tr>
                    <th className="px-2.5 py-2">Symbol</th>
                    <th className="px-2.5 py-2">Name</th>
                    <th className="px-2.5 py-2 text-right">Qty</th>
                    <th className="px-2.5 py-2 text-right">Value</th>
                    <th className="px-2.5 py-2 text-right">Unrealized P/L</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800/70">
                  {payload.investment_statement.holdings.map((h, i) => (
                    <tr key={`${h.symbol}-${i}`}>
                      <td className="px-2.5 py-1.5 font-mono-num font-bold">{h.symbol}</td>
                      <td className="max-w-[180px] truncate px-2.5 py-1.5 text-slate-500">
                        {h.name}
                      </td>
                      <td className="px-2.5 py-1.5 text-right font-mono-num">
                        {h.quantity.toFixed(3)}
                      </td>
                      <td className="px-2.5 py-1.5 text-right font-mono-num font-semibold">
                        {formatMoney(h.market_value_cents)}
                      </td>
                      <td className="px-2.5 py-1.5 text-right font-mono-num">
                        {h.unrealized_gain_cents !== null ? (
                          <span
                            className={
                              h.unrealized_gain_cents >= 0 ? 'text-emerald-400' : 'text-rose-400'
                            }
                          >
                            {formatMoney(h.unrealized_gain_cents, { showSign: true })}
                          </span>
                        ) : (
                          '—'
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      ) : (
        <div className="max-h-[360px] overflow-auto rounded-xl border border-slate-200 dark:border-slate-800">
          <table className="w-full text-left text-xs">
            <thead className="sticky top-0 bg-slate-100 text-[11px] uppercase text-slate-500 dark:bg-slate-950">
              <tr>
                <th className="p-2.5">Use</th>
                <th className="p-2.5">Date</th>
                <th className="p-2.5">Merchant &amp; What Was It?</th>
                <th className="p-2.5">Auto Bucket</th>
                <th className="p-2.5">Xfer</th>
                <th className="p-2.5 text-right">Amount</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
              {payload.transactions.length === 0 ? (
                <tr>
                  <td colSpan={6} className="p-6 text-center text-slate-500">
                    No transactions parsed (if this is a brokerage/savings balance statement, enter
                    Ending Balance above and commit!).
                  </td>
                </tr>
              ) : (
                payload.transactions.map((t, idx) => {
                  const matchedCat = categories.find((c) => c.id === t.category_id);
                  const isUncat = !matchedCat || matchedCat.name === 'Uncategorized';
                  return (
                    <tr key={idx} className={!t.include ? 'opacity-45' : ''}>
                      <td className="p-2 align-top">
                        <input
                          type="checkbox"
                          checked={t.include}
                          onChange={(e) => {
                            const next = [...payload.transactions];
                            next[idx] = { ...t, include: e.target.checked };
                            onChangePayload({ ...payload, transactions: next });
                          }}
                        />
                      </td>
                      <td className="p-2 align-top font-mono-num whitespace-nowrap text-slate-400">
                        {t.tx_date}
                      </td>
                      <td className="p-2">
                        <input
                          type="text"
                          value={t.merchant}
                          onChange={(e) => {
                            const next = [...payload.transactions];
                            next[idx] = { ...t, merchant: e.target.value };
                            onChangePayload({ ...payload, transactions: next });
                          }}
                          className="w-full rounded bg-transparent px-1 py-0.5 font-medium focus:bg-slate-800 focus:outline-none"
                        />
                        <input
                          type="text"
                          placeholder={
                            isUncat
                              ? 'Describe purchase (e.g. water bill, lunch, car payment) + Enter...'
                              : 'Optional note (re-classifies automatically)...'
                          }
                          value={t.notes ?? ''}
                          onChange={(e) => {
                            const next = [...payload.transactions];
                            next[idx] = { ...t, notes: e.target.value };
                            onChangePayload({ ...payload, transactions: next });
                          }}
                          onBlur={(e) => {
                            if (e.target.value.trim()) {
                              void onClassifyRow(idx, e.target.value);
                            }
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              void onClassifyRow(idx, (e.target as HTMLInputElement).value);
                            }
                          }}
                          className={`mt-1 w-full rounded-md border px-2 py-1 text-[11px] outline-none transition ${
                            isUncat
                              ? 'border-indigo-500/40 bg-indigo-500/5 text-slate-200 placeholder:text-indigo-300/70 focus:border-indigo-400'
                              : 'border-transparent bg-slate-100/60 text-slate-500 placeholder:text-slate-500/70 focus:border-slate-700 focus:bg-slate-900 focus:text-slate-200 dark:bg-slate-950/60'
                          }`}
                        />
                        {t.is_duplicate && (
                          <span className="mt-1 inline-block rounded bg-amber-500/20 px-1.5 text-[10px] text-amber-400">
                            Possible duplicate
                          </span>
                        )}
                      </td>
                      <td className="p-2 align-top">
                        {editingCatRowIdx === idx ? (
                          <select
                            autoFocus
                            value={t.category_id ?? ''}
                            onBlur={() => setEditingCatRowIdx(null)}
                            onChange={(e) => {
                              const cid = e.target.value || null;
                              const found = categories.find((c) => c.id === cid);
                              const next = [...payload.transactions];
                              next[idx] = {
                                ...t,
                                category_id: cid,
                                category_name: found?.name ?? null,
                              };
                              onChangePayload({ ...payload, transactions: next });
                              setEditingCatRowIdx(null);
                            }}
                            className="rounded border border-slate-300 bg-white px-1.5 py-1 text-[11px] dark:border-slate-700 dark:bg-slate-950"
                          >
                            <option value="">Uncategorized</option>
                            {categories.map((c) => (
                              <option key={c.id} value={c.id}>
                                {c.name}
                              </option>
                            ))}
                          </select>
                        ) : (
                          <button
                            type="button"
                            title="Auto-classified — click only if you want to override manually"
                            onClick={() => setEditingCatRowIdx(idx)}
                            className="inline-flex items-center gap-1.5 rounded-full border border-slate-200 bg-slate-50 px-2.5 py-1 text-[11px] font-medium text-slate-800 hover:border-indigo-500/60 dark:border-slate-700/80 dark:bg-slate-950/80 dark:text-slate-100"
                          >
                            <span
                              className="h-2 w-2 rounded-full"
                              style={{ backgroundColor: matchedCat?.color ?? '#71717a' }}
                            />
                            <span className="whitespace-nowrap">
                              {matchedCat?.name ?? 'Uncategorized'}
                            </span>
                          </button>
                        )}
                      </td>
                      <td className="p-2 align-top text-center">
                        <input
                          type="checkbox"
                          checked={t.is_transfer}
                          onChange={(e) => {
                            const next = [...payload.transactions];
                            next[idx] = { ...t, is_transfer: e.target.checked };
                            onChangePayload({ ...payload, transactions: next });
                          }}
                        />
                      </td>
                      <td
                        className={`p-2 align-top text-right font-mono-num font-semibold whitespace-nowrap ${
                          t.amount_cents < 0 ? 'text-rose-400' : 'text-emerald-400'
                        }`}
                      >
                        {formatMoney(t.amount_cents, { showSign: true })}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
