import { useCallback, useEffect, useReducer, useRef, useState } from 'react';
import { ArrowLeft, BarChart3, FileX2, Link2, Plus, RotateCcw, X } from 'lucide-react';
import { api } from '../lib/api';
import { formatMoney } from '../lib/format';
import type {
  Account,
  Category,
  PageKey,
  TransactionChartMode,
  TransactionExpanded,
  TransactionsFilterIntent,
  TransactionsPage as TxPage,
  TransactionsSummaryResponse,
  UpdateTransactionResponse,
} from '../lib/types';
import { FilteredMonthlyBarChart, RankedBreakdownBarChart } from '../components/charts/SpendingCharts';
import {
  createFilterStateFromIntent,
  hasActiveTxFilters,
  txFilterReducer,
} from '../components/transactions/filters';
import {
  SimilarPropagationBanner,
  type SimilarPropagationPrompt,
} from '../components/transactions/SimilarPropagationBanner';
import { TransactionFilterBar } from '../components/transactions/TransactionFilterBar';
import { TransactionTable } from '../components/transactions/TransactionTable';
import { AddTransactionModal } from '../components/transactions/AddTransactionModal';
import { TransferLinkModal } from '../components/transactions/TransferLinkModal';

interface TransactionsPageProps {
  filterIntent?: TransactionsFilterIntent | null;
  intentVersion?: number;
  onNavigate?: (page: PageKey) => void;
  onFiltersChanged?: (snapshot: {
    search?: string;
    merchant?: string;
    account_id?: string;
    category_id?: string;
    month?: string;
    from_date?: string;
    to_date?: string;
    direction?: string;
  }) => void;
}

const PAGE_SIZE = 200;

export function TransactionsPage({
  filterIntent,
  intentVersion = 0,
  onNavigate,
  onFiltersChanged,
}: TransactionsPageProps) {
  const [page, setPage] = useState<TxPage | null>(null);
  const [summary, setSummary] = useState<TransactionsSummaryResponse | null>(null);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [transferTx, setTransferTx] = useState<TransactionExpanded | null>(null);
  const [matching, setMatching] = useState(false);
  const [matchNotice, setMatchNotice] = useState<string | null>(null);
  const [categories, setCategories] = useState<Category[]>([]);

  const [filters, dispatchFilters] = useReducer(
    txFilterReducer,
    filterIntent,
    createFilterStateFromIntent
  );
  const [debouncedSearch, setDebouncedSearch] = useState(() => filterIntent?.search ?? '');

  // Sync if a new filter intent arrives while already mounted
  const lastVersionRef = useRef(intentVersion);
  useEffect(() => {
    if (lastVersionRef.current === intentVersion) return;
    lastVersionRef.current = intentVersion;
    dispatchFilters({ type: 'APPLY_INTENT', intent: filterIntent });
    setDebouncedSearch(filterIntent?.search ?? '');
    setSelectedIds([]);
  }, [intentVersion, filterIntent]);

  useEffect(() => {
    if (filters.search === '') {
      setDebouncedSearch('');
      return;
    }
    const timer = window.setTimeout(() => setDebouncedSearch(filters.search), 200);
    return () => window.clearTimeout(timer);
  }, [filters.search]);

  useEffect(() => {
    let active = true;
    void Promise.all([api.listAccounts(), api.listCategories()]).then(([acctRes, catRes]) => {
      if (!active) return;
      setAccounts(acctRes);
      setCategories(catRes);
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    onFiltersChanged?.({
      search: filters.search || undefined,
      merchant: filters.merchant || undefined,
      account_id: filters.accountId || undefined,
      category_id: filters.categoryId || undefined,
      month: filters.month || undefined,
      from_date: filters.fromDate || undefined,
      to_date: filters.toDate || undefined,
      direction: filters.direction === 'all' ? undefined : filters.direction,
    });
  }, [
    filters.search,
    filters.merchant,
    filters.accountId,
    filters.categoryId,
    filters.month,
    filters.fromDate,
    filters.toDate,
    filters.direction,
    onFiltersChanged,
  ]);

  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [bulkCatId, setBulkCatId] = useState('');
  const [similarPrompt, setSimilarPrompt] = useState<SimilarPropagationPrompt | null>(null);
  const [applyingSimilar, setApplyingSimilar] = useState(false);
  const [actionNotice, setActionNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);

  const loadSeqRef = useRef(0);
  const load = useCallback(async () => {
    const seq = ++loadSeqRef.current;
    const filterParams = {
      search: debouncedSearch || undefined,
      search_regex: filters.searchRegex && debouncedSearch ? true : undefined,
      merchant: filters.merchant || undefined,
      account_id: filters.accountId || undefined,
      category_id: filters.categoryId || undefined,
      document_id: filters.documentId || undefined,
      has_document:
        filters.hasDocument === 'yes'
          ? true
          : filters.hasDocument === 'no'
            ? false
            : undefined,
      month: filters.month || undefined,
      from_date: filters.fromDate || undefined,
      to_date: filters.toDate || undefined,
      direction: filters.direction === 'all' ? undefined : filters.direction,
      include_transfers: filters.includeTransfers,
      include_excluded: filters.includeExcluded,
      min_amount_cents: filters.minAmountCents ?? undefined,
      max_amount_cents: filters.maxAmountCents ?? undefined,
      sort_by: filters.sortBy,
    };
    try {
      const [txRes, sumRes] = await Promise.all([
        api.listTransactions({
          ...filterParams,
          limit: PAGE_SIZE,
          offset: filters.offset,
        }),
        filters.chartMode !== 'none' ? api.transactionsSummary(filterParams) : Promise.resolve(null),
      ]);
      if (seq !== loadSeqRef.current) return;
      setPage(txRes);
      if (sumRes) setSummary(sumRes);
      setError(null);
    } catch (err) {
      if (seq !== loadSeqRef.current) return;
      setError(err instanceof Error ? err.message : 'Failed loading transactions');
    }
  }, [
    debouncedSearch,
    filters.searchRegex,
    filters.merchant,
    filters.accountId,
    filters.categoryId,
    filters.documentId,
    filters.hasDocument,
    filters.month,
    filters.fromDate,
    filters.toDate,
    filters.direction,
    filters.includeTransfers,
    filters.includeExcluded,
    filters.minAmountCents,
    filters.maxAmountCents,
    filters.sortBy,
    filters.chartMode,
    filters.offset,
  ]);

  useEffect(() => {
    void load();
  }, [load]);

  const captureSimilarPrompt = (res: UpdateTransactionResponse) => {
    setActionNotice(null);
    if (res.similar_matches && res.similar_matches.other_count > 0) {
      setSimilarPrompt({
        txId: res.id,
        merchant: res.merchant,
        merchantPattern: res.similar_matches.merchant_pattern,
        categoryId: res.category_id,
        categoryName: res.category_name ?? 'Uncategorized',
        isTransfer: res.is_transfer === 1,
        matchingIds: res.similar_matches.matching_ids,
        uncategorizedIds: res.similar_matches.uncategorized_ids,
        otherCount: res.similar_matches.other_count,
        uncategorizedCount: res.similar_matches.uncategorized_count,
      });
    } else {
      setSimilarPrompt(null);
    }
  };

  const handleApplySimilar = async (mode: 'all' | 'uncategorized' | 'all_and_rule') => {
    if (!similarPrompt) return;
    setApplyingSimilar(true);
    setError(null);
    try {
      const targetLabel = similarPrompt.isTransfer
        ? `${similarPrompt.categoryName} (Transfer)`
        : similarPrompt.categoryName;
      if (mode === 'all_and_rule') {
        const res = await api.updateTransaction(similarPrompt.txId, {
          category_id: similarPrompt.categoryId,
          is_transfer: similarPrompt.isTransfer,
          apply_to_similar: true,
          create_rule: true,
        });
        setActionNotice(
          `Applied "${targetLabel}" to ${res.similar_applied_count} other "${similarPrompt.merchantPattern}" transaction${res.similar_applied_count === 1 ? '' : 's'} and saved a rule for future imports.`
        );
      } else {
        const ids =
          mode === 'uncategorized' ? similarPrompt.uncategorizedIds : similarPrompt.matchingIds;
        const res = await api.bulkUpdateTransactions({
          ids,
          category_id: similarPrompt.categoryId,
          is_transfer: similarPrompt.isTransfer,
        });
        setActionNotice(
          `Applied "${targetLabel}" to ${res.updated} other "${similarPrompt.merchantPattern}" transaction${res.updated === 1 ? '' : 's'}.`
        );
      }
      setSimilarPrompt(null);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed updating similar transactions');
    } finally {
      setApplyingSimilar(false);
    }
  };

  const handleDescribeRow = async (txId: string, description: string) => {
    const trimmed = description.trim();
    if (!trimmed) return;
    try {
      const res = await api.updateTransaction(txId, { notes: trimmed, auto_classify: true });
      captureSimilarPrompt(res);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed classifying transaction');
    }
  };

  const handleInlineCategory = async (txId: string, catId: string) => {
    try {
      const res = await api.updateTransaction(txId, { category_id: catId || null });
      captureSimilarPrompt(res);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed updating category');
    }
  };

  const handleToggleTransfer = async (txId: string, current: number) => {
    try {
      const res = await api.updateTransaction(txId, { is_transfer: current === 0 });
      captureSimilarPrompt(res);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed updating transfer flag');
    }
  };

  const handleAutoMatch = async () => {
    setMatching(true);
    setError(null);
    setMatchNotice(null);
    try {
      const res = await api.autoMatchTransfers();
      const parts = [
        res.linked === 0
          ? 'No new transfer pairs found.'
          : `Linked ${res.linked} transfer pair${res.linked === 1 ? '' : 's'}.`,
      ];
      if (res.ambiguous > 0) {
        parts.push(
          `${res.ambiguous} transfer${res.ambiguous === 1 ? ' has' : 's have'} more than one possible match; use Link… on the row to choose.`,
        );
      }
      setMatchNotice(parts.join(' '));
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed matching transfers');
    } finally {
      setMatching(false);
    }
  };

  const handleDelete = async (txId: string) => {
    try {
      await api.deleteTransaction(txId);
      setSelectedIds((prev) => prev.filter((id) => id !== txId));
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting transaction');
    }
  };

  const handleBulkCategory = async () => {
    if (!bulkCatId || selectedIds.length === 0) return;
    try {
      await api.bulkUpdateTransactions({ ids: selectedIds, category_id: bulkCatId });
      setSelectedIds([]);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed bulk updating categories');
    }
  };

  const handleBulkDelete = async () => {
    if (selectedIds.length === 0) return;
    try {
      await api.bulkUpdateTransactions({ ids: selectedIds, delete: true });
      setSelectedIds([]);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed bulk deleting transactions');
    }
  };

  const resetAllFilters = () => {
    dispatchFilters({ type: 'RESET' });
    setSelectedIds([]);
  };

  const hasActiveFilters = hasActiveTxFilters(filters);
  const promptRowVisible =
    !!similarPrompt && !!page?.items.some((t) => t.id === similarPrompt.txId);

  return (
    <div className="space-y-6">
      {/* Drill-down Context Banner */}
      {filterIntent && (filterIntent.returnTo || filterIntent.contextTitle) && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-indigo-500/30 bg-indigo-500/10 px-4 py-3 text-xs">
          <div className="flex flex-wrap items-center gap-3">
            {filterIntent.returnTo && onNavigate && (
              <button
                type="button"
                onClick={() => onNavigate(filterIntent.returnTo!)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3 py-1.5 font-semibold text-white transition hover:bg-indigo-500"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
                {filterIntent.returnLabel ?? 'Back to Overview'}
              </button>
            )}
            <div>
              {filterIntent.contextTitle && (
                <span className="font-semibold text-indigo-700 dark:text-indigo-200">
                  {filterIntent.contextTitle}
                </span>
              )}
              {filterIntent.contextSubtitle && (
                <span className="ml-2 text-indigo-600/80 dark:text-indigo-300/80">
                  • {filterIntent.contextSubtitle}
                </span>
              )}
            </div>
          </div>
          {hasActiveFilters && (
            <button
              type="button"
              onClick={resetAllFilters}
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1 font-medium text-indigo-600 hover:bg-indigo-500/15 dark:text-indigo-300"
            >
              <RotateCcw className="h-3 w-3" />
              Show All Transactions
            </button>
          )}
        </div>
      )}

      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Transactions Ledger</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Just describe what a purchase was (e.g. &ldquo;water bill&rdquo;, &ldquo;lunch&rdquo;,
            &ldquo;car payment&rdquo;) and press Enter—HomeBudget auto-buckets it and learns for
            future statements
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void handleAutoMatch()}
            disabled={matching}
            title="Pair transfer withdrawals and deposits of the same amount across your accounts"
            className="inline-flex items-center gap-2 rounded-xl border border-slate-300 px-4 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
          >
            <Link2 className="h-4 w-4" />
            {matching ? 'Matching…' : 'Match Transfers'}
          </button>
          <button
            onClick={() => setAddOpen(true)}
            className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-4 w-4" />
            Add Transaction
          </button>
        </div>
      </div>

      {matchNotice && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-indigo-500/30 bg-indigo-500/10 px-4 py-2.5 text-xs text-indigo-600 dark:text-indigo-300">
          <span>{matchNotice}</span>
          <button
            type="button"
            onClick={() => setMatchNotice(null)}
            className="rounded p-0.5 hover:bg-indigo-500/20"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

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

      <TransactionFilterBar
        filters={filters}
        accounts={accounts}
        categories={categories}
        hasActiveFilters={hasActiveFilters}
        dispatch={dispatchFilters}
        onResetAll={resetAllFilters}
      />

      {/* Summary, Native Chart Toggle & Bulk Action Bar */}
      {page && (
        <div
          data-ai-target="transactions-summary"
          className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200/80 bg-white px-5 py-3 text-xs dark:border-slate-800/80 dark:bg-slate-900/80"
        >
          <div className="flex flex-wrap items-center gap-5 font-mono-num">
            <span>
              Matches: <strong>{page.total}</strong>
            </span>
            <span className="text-emerald-500">
              Inflow: <strong>{formatMoney(page.total_inflow_cents)}</strong>
            </span>
            <span className="text-rose-400">
              Outflow: <strong>{formatMoney(page.total_outflow_cents)}</strong>
            </span>
            <span>
              Net:{' '}
              <strong>
                {formatMoney(page.total_inflow_cents - page.total_outflow_cents, { showSign: true })}
              </strong>
            </span>
            {page.missing_document_count > 0 && (
              <button
                type="button"
                onClick={() =>
                  dispatchFilters({
                    type: 'SET',
                    patch: { hasDocument: filters.hasDocument === 'no' ? 'all' : 'no' },
                  })
                }
                title={
                  filters.hasDocument === 'no'
                    ? 'Click to show all transactions'
                    : 'Click to filter transactions with no source document'
                }
                className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 font-sans text-[11px] font-semibold transition ${
                  filters.hasDocument === 'no'
                    ? 'border-amber-500 bg-amber-500/20 text-amber-700 dark:text-amber-200'
                    : 'border-amber-500/40 bg-amber-500/10 text-amber-700 hover:bg-amber-500/20 dark:text-amber-300'
                }`}
              >
                <FileX2 className="h-3 w-3" />
                {page.missing_document_count} without doc
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <div className="flex items-center gap-1 rounded-xl border border-slate-200 p-0.5 dark:border-slate-800">
              <span className="inline-flex items-center gap-1 px-2 text-[11px] font-medium text-slate-500">
                <BarChart3 className="h-3.5 w-3.5" />
                Chart
              </span>
              {(
                [
                  { key: 'none', label: 'Off' },
                  { key: 'monthly', label: 'Monthly' },
                  { key: 'category', label: 'Category' },
                  { key: 'merchant', label: 'Merchant' },
                ] as { key: TransactionChartMode; label: string }[]
              ).map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  onClick={() => dispatchFilters({ type: 'SET_CHART_MODE', chartMode: opt.key })}
                  className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold transition ${
                    filters.chartMode === opt.key
                      ? 'bg-indigo-600 text-white'
                      : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>

            {selectedIds.length > 0 && (
              <div className="flex items-center gap-2">
                <span className="font-semibold text-indigo-400">{selectedIds.length} selected</span>
                <select
                  value={bulkCatId}
                  onChange={(e) => setBulkCatId(e.target.value)}
                  className="rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs dark:border-slate-700 dark:bg-slate-950"
                >
                  <option value="">Set category...</option>
                  {categories.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
                <button
                  onClick={handleBulkCategory}
                  className="rounded-lg bg-indigo-600 px-2.5 py-1 font-semibold text-white hover:bg-indigo-500"
                >
                  Apply
                </button>
                <button
                  onClick={handleBulkDelete}
                  className="rounded-lg bg-rose-600/20 px-2.5 py-1 font-semibold text-rose-400 hover:bg-rose-600/30"
                >
                  Delete
                </button>
              </div>
            )}
          </div>
        </div>
      )}

      {/* First-class Filtered Transactions Visual Breakdown Chart */}
      {filters.chartMode !== 'none' && summary && (
        <div
          data-ai-target="transactions-chart"
          className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
        >
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-sm font-semibold">
                {filters.chartMode === 'monthly'
                  ? 'Monthly Trend (Filtered Ledger)'
                  : filters.chartMode === 'category'
                    ? 'Breakdown by Category (Filtered Ledger)'
                    : 'Top Merchants (Filtered Ledger)'}
              </h2>
              <p className="text-[11px] text-slate-500">
                {filters.chartMode === 'monthly'
                  ? 'Click any month bar to focus that month • Excludes internal transfers from totals'
                  : filters.chartMode === 'category'
                    ? 'Click any category bar to filter the table'
                    : 'Click any merchant bar to filter the table'}
              </p>
            </div>
            <button
              type="button"
              onClick={() => dispatchFilters({ type: 'SET_CHART_MODE', chartMode: 'none' })}
              className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
              title="Hide chart"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
          {filters.chartMode === 'monthly' && (
            <FilteredMonthlyBarChart
              data={summary.by_month}
              onSelectMonth={(m) => dispatchFilters({ type: 'SET_MONTH', month: m })}
            />
          )}
          {filters.chartMode === 'category' && (
            <RankedBreakdownBarChart
              items={summary.by_category.map((c) => ({
                key: c.category_id ?? '__uncategorized__',
                label: c.category_name,
                amountCents:
                  filters.direction === 'income'
                    ? c.income_cents
                    : c.spent_cents || c.income_cents,
                count: c.count,
                color: c.color,
              }))}
              emptyLabel="No category breakdown available for this filter."
              onSelectItem={(item) => dispatchFilters({ type: 'SET', patch: { categoryId: item.key } })}
            />
          )}
          {filters.chartMode === 'merchant' && (
            <RankedBreakdownBarChart
              items={summary.by_merchant.map((m) => ({
                key: m.merchant,
                label: m.merchant,
                amountCents:
                  filters.direction === 'income'
                    ? m.income_cents
                    : m.spent_cents || m.income_cents,
                count: m.count,
              }))}
              emptyLabel="No merchant breakdown available for this filter."
              defaultColor="#6366f1"
              onSelectItem={(item) => dispatchFilters({ type: 'SET', patch: { merchant: item.key } })}
            />
          )}
        </div>
      )}

      {/* Propagation confirmation notice */}
      {actionNotice && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-600 dark:text-emerald-300">
          <span>{actionNotice}</span>
          <button
            type="button"
            onClick={() => setActionNotice(null)}
            className="rounded p-0.5 hover:bg-emerald-500/20"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Top similar-transactions prompt (when the edited row moved out of the current filtered view) */}
      {similarPrompt && !promptRowVisible && (
        <div className="rounded-2xl border border-indigo-500/40 bg-indigo-500/10 px-4 py-3">
          <SimilarPropagationBanner
            prompt={similarPrompt}
            applying={applyingSimilar}
            onApply={(mode) => void handleApplySimilar(mode)}
            onDismiss={() => setSimilarPrompt(null)}
          />
        </div>
      )}

      <TransactionTable
        page={page}
        pageSize={PAGE_SIZE}
        offset={filters.offset}
        categories={categories}
        selectedIds={selectedIds}
        similarPrompt={similarPrompt}
        applyingSimilar={applyingSimilar}
        onToggleSelect={(id) =>
          setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]))
        }
        onToggleSelectAll={(checked) =>
          setSelectedIds(checked && page ? page.items.map((t) => t.id) : [])
        }
        onDescribeRow={handleDescribeRow}
        onInlineCategory={handleInlineCategory}
        onToggleTransfer={handleToggleTransfer}
        onOpenTransfer={setTransferTx}
        onDelete={handleDelete}
        onApplySimilar={(mode) => void handleApplySimilar(mode)}
        onDismissSimilar={() => setSimilarPrompt(null)}
        onChangeOffset={(next) => dispatchFilters({ type: 'SET_OFFSET', offset: next })}
        onFilterMissingDoc={() =>
          dispatchFilters({
            type: 'SET',
            patch: { hasDocument: filters.hasDocument === 'no' ? 'all' : 'no' },
          })
        }
      />

      <TransferLinkModal
        tx={transferTx}
        accounts={accounts}
        onClose={() => setTransferTx(null)}
        onChanged={load}
      />

      <AddTransactionModal
        open={addOpen}
        accounts={accounts}
        categories={categories}
        onClose={() => setAddOpen(false)}
        onCreated={load}
      />
    </div>
  );
}
