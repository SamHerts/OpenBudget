import { Fragment, useState } from 'react';
import {
  ArrowLeftRight,
  ChevronLeft,
  ChevronRight,
  FileText,
  FileX2,
  Link2,
  Trash2,
} from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type {
  Category,
  TransactionExpanded,
  TransactionsPage as TxPage,
} from '../../lib/types';
import { TRANSFER_KIND_LABELS } from './TransferLinkModal';
import {
  SimilarPropagationBanner,
  type SimilarPropagationPrompt,
} from './SimilarPropagationBanner';

interface TransactionTableProps {
  page: TxPage | null;
  pageSize: number;
  offset: number;
  categories: Category[];
  selectedIds: string[];
  similarPrompt: SimilarPropagationPrompt | null;
  applyingSimilar: boolean;
  onToggleSelect: (id: string) => void;
  onToggleSelectAll: (checked: boolean) => void;
  onDescribeRow: (txId: string, description: string) => Promise<void>;
  onInlineCategory: (txId: string, catId: string) => Promise<void>;
  onToggleTransfer: (txId: string, current: number) => Promise<void>;
  /** Opens the transfer link view for a transfer-flagged row. */
  onOpenTransfer?: (tx: TransactionExpanded) => void;
  onDelete: (txId: string) => Promise<void>;
  onApplySimilar: (mode: 'all' | 'uncategorized' | 'all_and_rule') => void;
  onDismissSimilar: () => void;
  onChangeOffset: (nextOffset: number) => void;
  onFilterMissingDoc?: () => void;
}

function transferTitle(tx: TransactionExpanded): string {
  if (!tx.transfer_id) return 'Link this transfer to the other account';
  const kind = tx.transfer_kind ? TRANSFER_KIND_LABELS[tx.transfer_kind] : 'Transfer';
  const direction = tx.amount_cents < 0 ? 'to' : 'from';
  return `${kind} ${direction} ${tx.transfer_counterparty_account_name}`;
}

export function TransactionTable({
  page,
  pageSize,
  offset,
  categories,
  selectedIds,
  similarPrompt,
  applyingSimilar,
  onToggleSelect,
  onToggleSelectAll,
  onDescribeRow,
  onInlineCategory,
  onToggleTransfer,
  onOpenTransfer,
  onDelete,
  onApplySimilar,
  onDismissSimilar,
  onChangeOffset,
  onFilterMissingDoc,
}: TransactionTableProps) {
  const [noteDrafts, setNoteDrafts] = useState<Record<string, string>>({});
  const [editingCatTxId, setEditingCatTxId] = useState<string | null>(null);

  const showingFrom = page && page.total > 0 ? offset + 1 : 0;
  const showingTo = page ? Math.min(offset + page.items.length, page.total) : 0;
  const hasPrevPage = offset > 0;
  const hasNextPage = page ? offset + pageSize < page.total : false;

  const commitNoteDraft = async (txId: string, value: string) => {
    await onDescribeRow(txId, value);
    setNoteDrafts((prev) => {
      const copy = { ...prev };
      delete copy[txId];
      return copy;
    });
  };

  return (
    <div className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80">
      <div className="overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
            <tr>
              <th className="w-10 px-4 py-3">
                <input
                  type="checkbox"
                  checked={
                    !!page && page.items.length > 0 && selectedIds.length === page.items.length
                  }
                  onChange={(e) => onToggleSelectAll(e.target.checked)}
                />
              </th>
              <th className="px-4 py-3">Date</th>
              <th className="px-4 py-3">Merchant &amp; What Was It?</th>
              <th className="px-4 py-3">Account</th>
              <th className="px-4 py-3">Auto Bucket</th>
              <th className="px-4 py-3">Transfer</th>
              <th className="px-4 py-3 text-right">Amount</th>
              <th className="px-4 py-3 text-right">Source</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
            {!page || page.items.length === 0 ? (
              <tr>
                <td colSpan={8} className="px-4 py-10 text-center text-slate-500">
                  No matching transactions found.
                </td>
              </tr>
            ) : (
              page.items.map((tx) => {
                const isUncat = !tx.category_name || tx.category_name === 'Uncategorized';
                const missingDoc = !tx.document_id;
                const draftVal = noteDrafts[tx.id] ?? tx.notes;

                return (
                  <Fragment key={tx.id}>
                    <tr
                      data-ai-target={`tx-${tx.id}`}
                      className={`transition hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
                        missingDoc
                          ? 'border-l-2 border-l-amber-500/75 bg-amber-500/[0.04] dark:bg-amber-500/[0.06]'
                          : ''
                      }`}
                    >
                      <td className="px-4 py-2.5 align-top">
                        <input
                          type="checkbox"
                          checked={selectedIds.includes(tx.id)}
                          onChange={() => onToggleSelect(tx.id)}
                        />
                      </td>
                      <td className="px-4 py-2.5 align-top font-mono-num whitespace-nowrap text-slate-500">
                        {tx.tx_date}
                      </td>
                      <td className="px-4 py-2.5">
                        <div className="font-medium text-slate-900 dark:text-slate-100">
                          {tx.merchant}
                        </div>
                        <input
                          type="text"
                          value={draftVal}
                          placeholder={
                            isUncat
                              ? 'Describe purchase (e.g. water bill, lunch, car payment) + Enter...'
                              : 'Add/edit description to re-classify...'
                          }
                          onChange={(e) =>
                            setNoteDrafts((prev) => ({ ...prev, [tx.id]: e.target.value }))
                          }
                          onBlur={(e) => {
                            if (e.target.value.trim() && e.target.value !== tx.notes) {
                              void commitNoteDraft(tx.id, e.target.value);
                            }
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              void commitNoteDraft(tx.id, (e.target as HTMLInputElement).value);
                            }
                          }}
                          className={`mt-1 w-full max-w-sm rounded-md border px-2 py-1 text-[11px] outline-none transition ${
                            isUncat
                              ? 'border-indigo-500/40 bg-indigo-500/5 text-slate-800 placeholder:text-indigo-400/80 focus:border-indigo-400 dark:text-slate-200 dark:placeholder:text-indigo-300/70'
                              : 'border-transparent bg-slate-100/60 text-slate-600 placeholder:text-slate-400 focus:border-slate-300 focus:bg-white focus:text-slate-900 dark:bg-slate-950/50 dark:text-slate-400 dark:placeholder:text-slate-500/60 dark:focus:border-slate-700 dark:focus:bg-slate-950 dark:focus:text-slate-100'
                          }`}
                        />
                      </td>
                      <td className="px-4 py-2.5 align-top whitespace-nowrap text-slate-500">
                        {tx.account_name}
                      </td>
                      <td className="px-4 py-2.5 align-top">
                        {editingCatTxId === tx.id ? (
                          <select
                            autoFocus
                            value={tx.category_id ?? ''}
                            onBlur={() => setEditingCatTxId(null)}
                            onChange={(e) => {
                              setEditingCatTxId(null);
                              void onInlineCategory(tx.id, e.target.value);
                            }}
                            className="rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs dark:border-slate-700 dark:bg-slate-950"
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
                            onClick={() => setEditingCatTxId(tx.id)}
                            className="inline-flex items-center gap-1.5 rounded-full border border-slate-200 bg-slate-50 px-2.5 py-1 text-[11px] font-medium hover:border-indigo-500/60 dark:border-slate-700/80 dark:bg-slate-950/80"
                          >
                            <span
                              className="h-2 w-2 rounded-full"
                              style={{ backgroundColor: tx.category_color ?? '#71717a' }}
                            />
                            <span className="whitespace-nowrap">
                              {tx.category_name ?? 'Uncategorized'}
                            </span>
                          </button>
                        )}
                      </td>
                      <td className="px-4 py-2.5 align-top">
                        <button
                          onClick={() => void onToggleTransfer(tx.id, tx.is_transfer)}
                          className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                            tx.is_transfer
                              ? 'bg-slate-500/20 text-slate-700 dark:text-slate-300'
                              : 'text-slate-500 hover:bg-slate-200 hover:text-slate-800 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200'
                          }`}
                        >
                          <ArrowLeftRight className="h-3 w-3" />
                          {tx.is_transfer ? 'Transfer' : 'No'}
                        </button>
                        {tx.is_transfer && onOpenTransfer ? (
                          <button
                            type="button"
                            onClick={() => onOpenTransfer(tx)}
                            title={transferTitle(tx)}
                            className={`mt-1 flex max-w-[11rem] items-center gap-1 text-[11px] ${
                              tx.transfer_id
                                ? 'text-indigo-500 hover:underline dark:text-indigo-300'
                                : 'text-amber-600 hover:underline dark:text-amber-400'
                            }`}
                          >
                            <Link2 className="h-3 w-3 shrink-0" />
                            <span className="truncate">
                              {tx.transfer_id
                                ? `${tx.amount_cents < 0 ? '→' : '←'} ${tx.transfer_counterparty_account_name}`
                                : 'Link…'}
                            </span>
                          </button>
                        ) : null}
                      </td>
                      <td
                        className={`px-4 py-2.5 align-top text-right font-mono-num font-semibold whitespace-nowrap ${
                          tx.is_transfer
                            ? 'text-slate-400'
                            : tx.amount_cents < 0
                              ? 'text-rose-400'
                              : 'text-emerald-400'
                        }`}
                      >
                        {formatMoney(tx.amount_cents, { showSign: true })}
                        {tx.mortgage_principal_cents !== null && (
                          <div
                            className="mt-0.5 text-[10px] font-normal text-emerald-600 dark:text-emerald-400"
                            title={`Matched to its mortgage statement. Principal ${formatMoney(
                              tx.mortgage_principal_cents,
                            )} counts as Saved & Invested; interest ${formatMoney(
                              tx.mortgage_interest_cents ?? 0,
                            )} and escrow ${formatMoney(tx.mortgage_escrow_cents ?? 0)} count as spending.`}
                          >
                            {formatMoney(tx.mortgage_principal_cents)} principal
                          </div>
                        )}
                      </td>
                      <td className="px-4 py-2.5 align-top text-right whitespace-nowrap">
                        <div className="inline-flex items-center gap-2">
                          {tx.document_id ? (
                            <a
                              href={`/api/v1/inbox/${tx.document_id}/file`}
                              target="_blank"
                              rel="noreferrer"
                              title={tx.document_filename ?? 'View source document'}
                              className="inline-flex items-center gap-1 rounded-full bg-indigo-500/10 px-2 py-0.5 text-[10px] font-semibold text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300"
                            >
                              <FileText className="h-3 w-3" />
                              Doc
                            </a>
                          ) : (
                            <button
                              type="button"
                              onClick={() => onFilterMissingDoc?.()}
                              title="No associated source document (manual entry or source file deleted) — click to filter undocumented transactions"
                              className="inline-flex items-center gap-1 rounded-full border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-700 hover:bg-amber-500/25 dark:text-amber-300"
                            >
                              <FileX2 className="h-3 w-3" />
                              No doc
                            </button>
                          )}
                          <button
                            onClick={() => void onDelete(tx.id)}
                            title="Delete transaction"
                            className="text-slate-400 hover:text-rose-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                    {similarPrompt && similarPrompt.txId === tx.id && (
                      <tr className="bg-indigo-500/8 dark:bg-indigo-500/12">
                        <td colSpan={8} className="px-4 py-2.5">
                          <SimilarPropagationBanner
                            prompt={similarPrompt}
                            applying={applyingSimilar}
                            onApply={onApplySimilar}
                            onDismiss={onDismissSimilar}
                          />
                        </td>
                      </tr>
                    )}
                  </Fragment>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      {/* Pagination */}
      {page && page.total > pageSize && (
        <div className="flex items-center justify-between border-t border-slate-200 px-4 py-3 text-xs dark:border-slate-800">
          <span className="font-mono-num text-slate-500">
            Showing {showingFrom}–{showingTo} of {page.total}
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={!hasPrevPage}
              onClick={() => onChangeOffset(Math.max(0, offset - pageSize))}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1 font-medium text-slate-600 hover:bg-slate-100 disabled:opacity-40 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
              Prev
            </button>
            <button
              type="button"
              disabled={!hasNextPage}
              onClick={() => onChangeOffset(offset + pageSize)}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1 font-medium text-slate-600 hover:bg-slate-100 disabled:opacity-40 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
            >
              Next
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
