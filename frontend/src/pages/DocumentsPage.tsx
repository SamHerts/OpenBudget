import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  CalendarClock,
  Check,
  Copy,
  Download,
  ExternalLink,
  Eye,
  FileCode2,
  FileSpreadsheet,
  FileText,
  FolderOpen,
  HardDrive,
  Home,
  Inbox,
  Landmark,
  RotateCcw,
  Search,
  Trash2,
  TrendingUp,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import type {
  Account,
  DocumentRecord,
  DocumentsViewIntent,
  DocumentVaultItem,
  DocumentVaultResponse,
  InboxViewIntent,
  PageKey,
  TransactionsFilterIntent,
} from '../lib/types';

interface DocumentsPageProps {
  viewIntent?: DocumentsViewIntent | null;
  intentVersion?: number;
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
  onOpenInbox?: (intent: InboxViewIntent) => void;
  onNavigate?: (page: PageKey) => void;
  onDataChanged?: () => void;
}

const PAGE_SIZE = 100;

const KIND_LABELS: Record<string, string> = {
  statement: 'Bank / Card Statement',
  balance_statement: 'Balance Snapshot',
  mortgage: 'Mortgage Statement',
  paystub: 'Paystub',
  bill: 'Recurring Bill',
  w2: 'W-2 Form',
  tax_return: 'Form 1040 Return',
  unknown: 'Other / Unclassified',
};

const KIND_BADGE_CLASSES: Record<string, string> = {
  statement: 'bg-indigo-500/15 text-indigo-400',
  balance_statement: 'bg-sky-500/15 text-sky-400',
  mortgage: 'bg-amber-500/15 text-amber-400',
  paystub: 'bg-emerald-500/15 text-emerald-400',
  bill: 'bg-violet-500/15 text-violet-400',
  w2: 'bg-cyan-500/15 text-cyan-400',
  tax_return: 'bg-teal-500/15 text-teal-400',
  unknown: 'bg-slate-500/15 text-slate-400',
};

function kindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? kind.replace(/_/g, ' ');
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function totalLinkedCount(item: DocumentVaultItem): number {
  return (
    item.transaction_count +
    item.balance_snapshot_count +
    item.paystub_count +
    item.bill_payment_count +
    item.mortgage_statement_count +
    (item.investment_statement_count ?? 0) +
    item.w2_count +
    item.tax_return_count
  );
}

export function DocumentsPage({
  viewIntent,
  intentVersion = 0,
  onOpenTransactions,
  onOpenInbox,
  onNavigate,
  onDataChanged,
}: DocumentsPageProps) {
  const [vault, setVault] = useState<DocumentVaultResponse | null>(null);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Filters
  const [search, setSearch] = useState(() => viewIntent?.search ?? '');
  const [debouncedSearch, setDebouncedSearch] = useState(() => viewIntent?.search ?? '');
  const [kindFilter, setKindFilter] = useState<string>(() => viewIntent?.documentKind ?? 'all');
  const [statusFilter, setStatusFilter] = useState<string>(() => viewIntent?.status ?? 'all');
  const [yearFilter, setYearFilter] = useState<string>('all');
  const [accountFilter, setAccountFilter] = useState<string>('all');
  const [offset, setOffset] = useState(0);

  // Selected document viewer
  const [selectedItem, setSelectedItem] = useState<DocumentVaultItem | null>(null);
  const [selectedDetail, setSelectedDetail] = useState<DocumentRecord | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [previewMode, setPreviewMode] = useState<'file' | 'text'>('file');
  const [copiedText, setCopiedText] = useState(false);
  const [savingAccount, setSavingAccount] = useState(false);

  const pendingDocIdRef = useRef<string | undefined>(viewIntent?.documentId);
  const lastVersionRef = useRef(intentVersion);

  useEffect(() => {
    if (lastVersionRef.current === intentVersion) return;
    lastVersionRef.current = intentVersion;
    setSearch(viewIntent?.search ?? '');
    setDebouncedSearch(viewIntent?.search ?? '');
    setKindFilter(viewIntent?.documentKind ?? 'all');
    setStatusFilter(viewIntent?.status ?? 'all');
    setYearFilter('all');
    setAccountFilter('all');
    setOffset(0);
    pendingDocIdRef.current = viewIntent?.documentId;
  }, [intentVersion, viewIntent]);

  useEffect(() => {
    if (search === '') {
      setDebouncedSearch('');
      return;
    }
    const t = window.setTimeout(() => setDebouncedSearch(search), 200);
    return () => window.clearTimeout(t);
  }, [search]);

  useEffect(() => {
    let active = true;
    void api
      .listAccounts()
      .then((res) => {
        if (active) setAccounts(res);
      })
      .catch(() => {
        // non-blocking
      });
    return () => {
      active = false;
    };
  }, []);

  const detailSeqRef = useRef(0);
  const openVaultItem = useCallback(async (item: DocumentVaultItem) => {
    const seq = ++detailSeqRef.current;
    setSelectedItem(item);
    setSelectedDetail(null);
    setPreviewMode(item.mime_type === 'application/pdf' ? 'file' : 'text');
    setLoadingDetail(true);
    try {
      const detail = await api.getDocument(item.id);
      if (seq !== detailSeqRef.current) return;
      setSelectedDetail(detail);
    } catch (err) {
      if (seq !== detailSeqRef.current) return;
      setError(err instanceof Error ? err.message : 'Failed loading document details');
    } finally {
      if (seq === detailSeqRef.current) setLoadingDetail(false);
    }
  }, []);

  const loadSeqRef = useRef(0);
  const loadVault = useCallback(async () => {
    const seq = ++loadSeqRef.current;
    try {
      const res = await api.listDocumentVault({
        status: statusFilter === 'all' ? undefined : statusFilter,
        kind: kindFilter === 'all' ? undefined : kindFilter,
        account_id: accountFilter === 'all' ? undefined : accountFilter,
        year: yearFilter === 'all' ? undefined : yearFilter,
        search: debouncedSearch.trim() || undefined,
        limit: PAGE_SIZE,
        offset,
      });
      if (seq !== loadSeqRef.current) return;
      setVault(res);
      setError(null);

      if (pendingDocIdRef.current) {
        const targetId = pendingDocIdRef.current;
        pendingDocIdRef.current = undefined;
        const match = res.items.find((d) => d.id === targetId);
        if (match) {
          void openVaultItem(match);
        } else {
          // Document may be outside current filter; fetch directly so deep links always open
          try {
            const direct = await api.getDocument(targetId);
            if (seq === loadSeqRef.current) {
              setSelectedItem({
                id: direct.id,
                original_filename: direct.original_filename,
                mime_type: direct.mime_type,
                file_size_bytes: direct.file_size_bytes,
                sha256: direct.sha256,
                source: direct.source,
                document_kind: direct.document_kind,
                parser_used: direct.parser_used,
                account_id: direct.account_id,
                account_name: null,
                status: direct.status,
                error_message: direct.error_message,
                statement_date: direct.statement_date,
                committed_at: direct.committed_at,
                created_at: direct.created_at,
                has_extracted_text: direct.extracted_text ? 1 : 0,
                transaction_count: 0,
                balance_snapshot_count: 0,
                paystub_count: 0,
                bill_payment_count: 0,
                mortgage_statement_count: 0,
                investment_statement_count: 0,
                w2_count: 0,
                tax_return_count: 0,
              });
              setSelectedDetail(direct);
              setPreviewMode(direct.mime_type === 'application/pdf' ? 'file' : 'text');
            }
          } catch {
            // ignore missing target
          }
        }
      }
    } catch (err) {
      if (seq !== loadSeqRef.current) return;
      setError(err instanceof Error ? err.message : 'Failed loading source documents');
    } finally {
      if (seq === loadSeqRef.current) setLoading(false);
    }
  }, [statusFilter, kindFilter, accountFilter, yearFilter, debouncedSearch, offset, openVaultItem]);

  useEffect(() => {
    void loadVault();
  }, [loadVault]);

  const handleUpdateAccount = async (item: DocumentVaultItem, nextAccountId: string) => {
    setSavingAccount(true);
    setError(null);
    try {
      const updated = await api.updateDocument(item.id, {
        account_id: nextAccountId || null,
      });
      const acctName = accounts.find((a) => a.id === updated.account_id)?.name ?? null;
      setSelectedItem((cur) =>
        cur && cur.id === item.id
          ? { ...cur, account_id: updated.account_id, account_name: acctName }
          : cur
      );
      setSelectedDetail((cur) => (cur && cur.id === item.id ? updated : cur));
      await loadVault();
      onDataChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed updating document account');
    } finally {
      setSavingAccount(false);
    }
  };

  const handleDelete = async (item: DocumentVaultItem) => {
    if (
      !confirm(
        `Permanently delete "${item.original_filename}" from the archive? Linked ledger records will remain, but the source file will be removed.`
      )
    ) {
      return;
    }
    try {
      await api.deleteDocument(item.id);
      if (selectedItem?.id === item.id) {
        setSelectedItem(null);
        setSelectedDetail(null);
      }
      await loadVault();
      onDataChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting document');
    }
  };

  const hasActiveFilters =
    search.trim() !== '' ||
    kindFilter !== 'all' ||
    statusFilter !== 'all' ||
    yearFilter !== 'all' ||
    accountFilter !== 'all';

  const resetFilters = () => {
    setSearch('');
    setDebouncedSearch('');
    setKindFilter('all');
    setStatusFilter('all');
    setYearFilter('all');
    setAccountFilter('all');
    setOffset(0);
  };

  const statusCounts = useMemo(() => {
    const map: Record<string, number> = {};
    for (const s of vault?.summary.by_status ?? []) {
      map[s.status] = s.count;
    }
    return map;
  }, [vault]);

  const totalPages = vault ? Math.max(1, Math.ceil(vault.total / PAGE_SIZE)) : 1;
  const currentPage = Math.floor(offset / PAGE_SIZE) + 1;

  return (
    <div className="space-y-6">
      {/* Page Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Source Documents</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Search, preview, and download archived statements, bills, mortgage PDFs, paystubs, and
            tax forms
          </p>
        </div>
        {vault && (
          <div className="flex flex-wrap items-center gap-3 text-xs">
            <div className="inline-flex items-center gap-2 rounded-xl border border-slate-200 bg-white px-3.5 py-2 dark:border-slate-800 dark:bg-slate-900">
              <FolderOpen className="h-4 w-4 text-indigo-400" />
              <span className="font-mono-num font-semibold">{vault.summary.total_count}</span>
              <span className="text-slate-500">
                file{vault.summary.total_count === 1 ? '' : 's'}
              </span>
            </div>
            <div className="inline-flex items-center gap-2 rounded-xl border border-slate-200 bg-white px-3.5 py-2 dark:border-slate-800 dark:bg-slate-900">
              <HardDrive className="h-4 w-4 text-emerald-400" />
              <span className="font-mono-num font-semibold">
                {formatBytes(vault.summary.total_bytes)}
              </span>
              <span className="text-slate-500">archived</span>
            </div>
          </div>
        )}
      </div>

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

      {/* Kind Quick-Filter Chips */}
      {vault && vault.summary.by_kind.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => {
              setKindFilter('all');
              setOffset(0);
            }}
            className={`rounded-xl px-3 py-1.5 text-xs font-semibold transition ${
              kindFilter === 'all'
                ? 'bg-indigo-600 text-white'
                : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:bg-slate-800'
            }`}
          >
            All Types ({vault.summary.total_count})
          </button>
          {vault.summary.by_kind.map((stat) => (
            <button
              key={stat.kind}
              type="button"
              onClick={() => {
                setKindFilter(kindFilter === stat.kind ? 'all' : stat.kind);
                setOffset(0);
              }}
              className={`rounded-xl px-3 py-1.5 text-xs font-semibold transition ${
                kindFilter === stat.kind
                  ? 'bg-indigo-600 text-white'
                  : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:bg-slate-800'
              }`}
            >
              {kindLabel(stat.kind)}{' '}
              <span className="ml-1 opacity-75">({stat.count})</span>
            </button>
          ))}
        </div>
      )}

      {/* Document Viewer Panel (when a document is selected) */}
      {selectedItem && (
        <div
          data-ai-target={`document-${selectedItem.id}`}
          className="rounded-2xl border border-indigo-500/40 bg-white p-5 shadow-xl dark:bg-slate-900"
        >
          <div className="mb-4 flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-4 dark:border-slate-800">
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <FileText className="h-5 w-5 shrink-0 text-indigo-400" />
                <h2 className="truncate text-base font-bold">{selectedItem.original_filename}</h2>
                <span
                  className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                    KIND_BADGE_CLASSES[selectedItem.document_kind] ?? KIND_BADGE_CLASSES.unknown
                  }`}
                >
                  {kindLabel(selectedItem.document_kind)}
                </span>
                <span
                  className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold capitalize ${
                    selectedItem.status === 'committed'
                      ? 'bg-emerald-500/15 text-emerald-500'
                      : selectedItem.status === 'staged'
                        ? 'bg-indigo-500/15 text-indigo-400'
                        : selectedItem.status === 'error'
                          ? 'bg-rose-500/15 text-rose-400'
                          : 'bg-slate-500/15 text-slate-400'
                  }`}
                >
                  {selectedItem.status}
                </span>
              </div>
              <p className="mt-1 text-xs text-slate-500">
                {selectedItem.account_name ? `${selectedItem.account_name} • ` : ''}
                {selectedItem.statement_date ? `Statement ${selectedItem.statement_date} • ` : ''}
                {formatBytes(selectedItem.file_size_bytes)} • Parser: {selectedItem.parser_used}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {(selectedItem.status === 'staged' || selectedItem.status === 'error') &&
                onOpenInbox && (
                  <button
                    type="button"
                    onClick={() =>
                      onOpenInbox({
                        status: selectedItem.status === 'error' ? 'error' : 'staged',
                        documentId: selectedItem.id,
                      })
                    }
                    className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-3 py-1.5 text-xs font-semibold text-indigo-400 hover:bg-indigo-500/20"
                  >
                    <Inbox className="h-3.5 w-3.5" />
                    Open in Staging
                  </button>
                )}
              <a
                href={`/api/v1/inbox/${selectedItem.id}/file?download=true`}
                download={selectedItem.original_filename}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-3 py-1.5 text-xs font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
              >
                <Download className="h-3.5 w-3.5" />
                Download
              </a>
              <a
                href={`/api/v1/inbox/${selectedItem.id}/file`}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-3 py-1.5 text-xs font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
              >
                <ExternalLink className="h-3.5 w-3.5" />
                Open Tab
              </a>
              <button
                type="button"
                onClick={() => {
                  setSelectedItem(null);
                  setSelectedDetail(null);
                }}
                className="rounded-lg px-2.5 py-1.5 text-xs text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                Close
              </button>
            </div>
          </div>

          <div className="grid gap-5 lg:grid-cols-12">
            {/* Document Preview */}
            <div className="flex flex-col rounded-xl border border-slate-200 dark:border-slate-800 lg:col-span-8">
              <div className="flex items-center justify-between border-b border-slate-200 px-3 py-2 text-xs dark:border-slate-800">
                <span className="font-semibold">Document Preview</span>
                <div className="flex items-center gap-1">
                  {selectedItem.mime_type === 'application/pdf' && (
                    <button
                      type="button"
                      onClick={() => setPreviewMode('file')}
                      className={`rounded-md px-2 py-1 ${
                        previewMode === 'file'
                          ? 'bg-indigo-500/15 text-indigo-400'
                          : 'text-slate-500 hover:text-slate-300'
                      }`}
                    >
                      <Eye className="mr-1 inline h-3.5 w-3.5" />
                      PDF File
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setPreviewMode('text')}
                    className={`rounded-md px-2 py-1 ${
                      previewMode === 'text'
                        ? 'bg-indigo-500/15 text-indigo-400'
                        : 'text-slate-500 hover:text-slate-300'
                    }`}
                  >
                    <FileCode2 className="mr-1 inline h-3.5 w-3.5" />
                    Extracted Text
                  </button>
                  {previewMode === 'text' && selectedDetail?.extracted_text && (
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(selectedDetail.extracted_text ?? '');
                        setCopiedText(true);
                        setTimeout(() => setCopiedText(false), 1500);
                      }}
                      title="Copy extracted text"
                      className="ml-1 rounded-md px-2 py-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
                    >
                      {copiedText ? (
                        <Check className="inline h-3.5 w-3.5 text-emerald-400" />
                      ) : (
                        <Copy className="inline h-3.5 w-3.5" />
                      )}
                    </button>
                  )}
                </div>
              </div>

              {previewMode === 'file' && selectedItem.mime_type === 'application/pdf' ? (
                <iframe
                  title={`PDF preview for ${selectedItem.original_filename}`}
                  src={`/api/v1/inbox/${selectedItem.id}/file`}
                  className="h-[540px] w-full rounded-b-xl bg-slate-950"
                />
              ) : loadingDetail ? (
                <div className="flex h-[540px] items-center justify-center text-slate-400">
                  <div className="h-6 w-6 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
                </div>
              ) : (
                <pre className="h-[540px] overflow-auto whitespace-pre-wrap p-3 font-mono text-[11px] leading-relaxed text-slate-600 dark:text-slate-300">
                  {selectedDetail?.extracted_text || '(No extracted text available for this file)'}
                </pre>
              )}
            </div>

            {/* Metadata & Linked Records */}
            <div className="flex flex-col gap-4 lg:col-span-4">
              <div className="rounded-xl border border-slate-200 bg-slate-50/70 p-4 text-xs dark:border-slate-800 dark:bg-slate-950/70">
                <h3 className="mb-3 font-semibold uppercase tracking-wider text-slate-500">
                  Linked Records
                </h3>
                {totalLinkedCount(selectedItem) === 0 ? (
                  <p className="text-slate-500">No committed ledger records linked to this file.</p>
                ) : (
                  <div className="flex flex-wrap gap-2">
                    {selectedItem.transaction_count > 0 && onOpenTransactions && (
                      <button
                        type="button"
                        onClick={() =>
                          onOpenTransactions({
                            documentId: selectedItem.id,
                            includeTransfers: true,
                            includeExcluded: true,
                            contextTitle: `Source: ${selectedItem.original_filename}`,
                            contextSubtitle: `${selectedItem.transaction_count} imported transaction${selectedItem.transaction_count === 1 ? '' : 's'}`,
                            returnTo: 'documents',
                            returnLabel: 'Back to Source Documents',
                          })
                        }
                        className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-1.5 font-semibold text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300"
                      >
                        <ArrowLeftRight className="h-3.5 w-3.5" />
                        {selectedItem.transaction_count} Transaction
                        {selectedItem.transaction_count === 1 ? '' : 's'}
                      </button>
                    )}
                    {selectedItem.mortgage_statement_count > 0 && onNavigate && (
                      <button
                        type="button"
                        onClick={() => onNavigate('mortgage')}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-500/10 px-2.5 py-1.5 font-semibold text-amber-500 hover:bg-amber-500/20 dark:text-amber-300"
                      >
                        <Home className="h-3.5 w-3.5" />
                        {selectedItem.mortgage_statement_count} Mortgage Statement
                        {selectedItem.mortgage_statement_count === 1 ? '' : 's'}
                      </button>
                    )}
                    {(selectedItem.investment_statement_count ?? 0) > 0 && onNavigate && (
                      <button
                        type="button"
                        onClick={() => onNavigate('investments')}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-1.5 font-semibold text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300"
                      >
                        <TrendingUp className="h-3.5 w-3.5" />
                        {selectedItem.investment_statement_count} Investment Statement
                        {selectedItem.investment_statement_count === 1 ? '' : 's'}
                      </button>
                    )}
                    {selectedItem.paystub_count > 0 && onNavigate && (
                      <button
                        type="button"
                        onClick={() => onNavigate('paystubs')}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1.5 font-semibold text-emerald-500 hover:bg-emerald-500/20 dark:text-emerald-300"
                      >
                        <FileSpreadsheet className="h-3.5 w-3.5" />
                        {selectedItem.paystub_count} Paystub
                        {selectedItem.paystub_count === 1 ? '' : 's'}
                      </button>
                    )}
                    {(selectedItem.w2_count > 0 || selectedItem.tax_return_count > 0) &&
                      onNavigate && (
                        <button
                          type="button"
                          onClick={() => onNavigate('taxes')}
                          className="inline-flex items-center gap-1.5 rounded-lg border border-cyan-500/30 bg-cyan-500/10 px-2.5 py-1.5 font-semibold text-cyan-500 hover:bg-cyan-500/20 dark:text-cyan-300"
                        >
                          <Landmark className="h-3.5 w-3.5" />
                          {[
                            selectedItem.w2_count > 0 ? `${selectedItem.w2_count} W-2` : null,
                            selectedItem.tax_return_count > 0
                              ? `${selectedItem.tax_return_count} 1040`
                              : null,
                          ]
                            .filter(Boolean)
                            .join(' • ')}
                        </button>
                      )}
                    {selectedItem.bill_payment_count > 0 && onNavigate && (
                      <button
                        type="button"
                        onClick={() => onNavigate('bills')}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-violet-500/30 bg-violet-500/10 px-2.5 py-1.5 font-semibold text-violet-500 hover:bg-violet-500/20 dark:text-violet-300"
                      >
                        <CalendarClock className="h-3.5 w-3.5" />
                        {selectedItem.bill_payment_count} Bill Payment
                        {selectedItem.bill_payment_count === 1 ? '' : 's'}
                      </button>
                    )}
                    {selectedItem.balance_snapshot_count > 0 && onNavigate && (
                      <button
                        type="button"
                        onClick={() => onNavigate('networth')}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/30 bg-sky-500/10 px-2.5 py-1.5 font-semibold text-sky-500 hover:bg-sky-500/20 dark:text-sky-300"
                      >
                        <TrendingUp className="h-3.5 w-3.5" />
                        {selectedItem.balance_snapshot_count} Balance Snapshot
                        {selectedItem.balance_snapshot_count === 1 ? '' : 's'}
                      </button>
                    )}
                  </div>
                )}
              </div>

              <div className="rounded-xl border border-slate-200 bg-slate-50/70 p-4 text-xs dark:border-slate-800 dark:bg-slate-950/70">
                <h3 className="mb-3 font-semibold uppercase tracking-wider text-slate-500">
                  File Metadata
                </h3>
                <dl className="space-y-2">
                  <div className="flex justify-between gap-2">
                    <dt className="text-slate-500">Type</dt>
                    <dd className="font-mono text-[11px]">{selectedItem.mime_type}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-slate-500">Size</dt>
                    <dd className="font-mono-num">{formatBytes(selectedItem.file_size_bytes)}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-slate-500">Source</dt>
                    <dd className="capitalize">{selectedItem.source.replace(/_/g, ' ')}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-slate-500">Parser</dt>
                    <dd className="font-mono text-[11px]">{selectedItem.parser_used}</dd>
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <dt className="shrink-0 text-slate-500">Account</dt>
                    <dd className="min-w-0 flex-1 text-right">
                      <select
                        aria-label="Linked account"
                        disabled={savingAccount}
                        value={selectedItem.account_id ?? ''}
                        onChange={(e) => void handleUpdateAccount(selectedItem, e.target.value)}
                        className="max-w-full rounded-lg border border-slate-300 bg-white px-2 py-1 text-right text-[11px] font-medium text-slate-900 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
                      >
                        <option value="">None (Unassigned)</option>
                        {accounts.map((a) => (
                          <option key={a.id} value={a.id}>
                            {a.name}
                          </option>
                        ))}
                      </select>
                    </dd>
                  </div>
                  {selectedItem.statement_date && (
                    <div className="flex justify-between gap-2">
                      <dt className="text-slate-500">Statement Date</dt>
                      <dd className="font-mono-num">{selectedItem.statement_date}</dd>
                    </div>
                  )}
                  <div className="flex justify-between gap-2">
                    <dt className="text-slate-500">Ingested</dt>
                    <dd className="font-mono-num text-[11px]">{selectedItem.created_at}</dd>
                  </div>
                  {selectedItem.committed_at && (
                    <div className="flex justify-between gap-2">
                      <dt className="text-slate-500">Committed</dt>
                      <dd className="font-mono-num text-[11px]">{selectedItem.committed_at}</dd>
                    </div>
                  )}
                  <div className="flex justify-between gap-2">
                    <dt className="text-slate-500">SHA-256</dt>
                    <dd
                      title={selectedItem.sha256}
                      className="font-mono text-[11px] text-slate-400"
                    >
                      {selectedItem.sha256.slice(0, 14)}…
                    </dd>
                  </div>
                </dl>
                {selectedItem.error_message && (
                  <div className="mt-3 rounded-lg border border-rose-500/30 bg-rose-500/10 p-2.5 text-[11px] text-rose-400">
                    {selectedItem.error_message}
                  </div>
                )}
              </div>

              <div className="mt-auto flex justify-end">
                <button
                  type="button"
                  onClick={() => void handleDelete(selectedItem)}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-1.5 text-xs font-semibold text-rose-400 hover:bg-rose-500/20"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  Delete Archived File
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Filter Bar */}
      <div className="rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80">
        <div className="grid gap-3 md:grid-cols-12">
          <div className="relative md:col-span-5">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
            <input
              type="text"
              placeholder="Search filename, account, parser, or text inside PDFs..."
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setOffset(0);
              }}
              className="w-full rounded-xl border border-slate-300 bg-white py-2 pl-9 pr-3 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>

          <select
            value={kindFilter}
            onChange={(e) => {
              setKindFilter(e.target.value);
              setOffset(0);
            }}
            aria-label="Filter by document type"
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100 md:col-span-2"
          >
            <option value="all">All Types</option>
            {Object.entries(KIND_LABELS).map(([k, label]) => (
              <option key={k} value={k}>
                {label}
              </option>
            ))}
          </select>

          <select
            value={yearFilter}
            onChange={(e) => {
              setYearFilter(e.target.value);
              setOffset(0);
            }}
            aria-label="Filter by year"
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100 md:col-span-2"
          >
            <option value="all">All Years</option>
            {(vault?.summary.years ?? []).map((yr) => (
              <option key={yr} value={yr}>
                {yr}
              </option>
            ))}
          </select>

          <select
            value={accountFilter}
            onChange={(e) => {
              setAccountFilter(e.target.value);
              setOffset(0);
            }}
            aria-label="Filter by account"
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100 md:col-span-3"
          >
            <option value="all">All Accounts</option>
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </div>

        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-slate-200/80 pt-3 dark:border-slate-800/80">
          <div className="flex flex-wrap gap-1.5">
            {(['all', 'committed', 'staged', 'error', 'discarded'] as const).map((st) => {
              const count =
                st === 'all' ? (vault?.summary.total_count ?? 0) : (statusCounts[st] ?? 0);
              return (
                <button
                  key={st}
                  type="button"
                  onClick={() => {
                    setStatusFilter(st);
                    setOffset(0);
                  }}
                  className={`rounded-lg px-2.5 py-1 text-xs font-semibold capitalize transition ${
                    statusFilter === st
                      ? 'bg-indigo-600 text-white'
                      : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                  }`}
                >
                  {st}
                  <span className="ml-1 opacity-75">({count})</span>
                </button>
              );
            })}
          </div>
          {hasActiveFilters && (
            <button
              type="button"
              onClick={resetFilters}
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium text-indigo-500 hover:bg-indigo-500/10 dark:text-indigo-400"
            >
              <RotateCcw className="h-3 w-3" />
              Reset Filters
            </button>
          )}
        </div>
      </div>

      {/* Document Archive Table */}
      <div
        data-ai-target="documents-list"
        className="rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-3.5 text-xs dark:border-slate-800">
          <span className="font-semibold">
            {vault ? `${vault.total} matching document${vault.total === 1 ? '' : 's'}` : 'Loading...'}
          </span>
          {totalPages > 1 && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={offset === 0}
                onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}
                className="rounded-lg border border-slate-300 px-2.5 py-1 font-semibold disabled:opacity-40 dark:border-slate-700"
              >
                Prev
              </button>
              <span className="font-mono-num text-slate-500">
                Page {currentPage} / {totalPages}
              </span>
              <button
                type="button"
                disabled={offset + PAGE_SIZE >= (vault?.total ?? 0)}
                onClick={() => setOffset(offset + PAGE_SIZE)}
                className="rounded-lg border border-slate-300 px-2.5 py-1 font-semibold disabled:opacity-40 dark:border-slate-700"
              >
                Next
              </button>
            </div>
          )}
        </div>

        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <th className="px-4 py-3">File</th>
                <th className="px-4 py-3">Type</th>
                <th className="px-4 py-3">Date</th>
                <th className="px-4 py-3">Linked Records</th>
                <th className="px-4 py-3">Status</th>
                <th className="px-4 py-3 text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
              {loading ? (
                <tr>
                  <td colSpan={6} className="px-4 py-12 text-center text-slate-500">
                    Loading source documents...
                  </td>
                </tr>
              ) : !vault || vault.items.length === 0 ? (
                <tr>
                  <td colSpan={6} className="px-4 py-12 text-center text-slate-500">
                    {hasActiveFilters
                      ? 'No source documents match your current filters.'
                      : 'No archived source documents yet. Drop statements or forms in Inbox & Staging to archive them here.'}
                  </td>
                </tr>
              ) : (
                vault.items.map((doc) => {
                  const linkedBadges: string[] = [];
                  if (doc.transaction_count > 0) {
                    linkedBadges.push(`${doc.transaction_count} txns`);
                  }
                  if (doc.mortgage_statement_count > 0) {
                    linkedBadges.push(`${doc.mortgage_statement_count} mortgage`);
                  }
                  if ((doc.investment_statement_count ?? 0) > 0) {
                    linkedBadges.push(`${doc.investment_statement_count} investment`);
                  }
                  if (doc.paystub_count > 0) {
                    linkedBadges.push(`${doc.paystub_count} paystub`);
                  }
                  if (doc.w2_count > 0) {
                    linkedBadges.push(`${doc.w2_count} W-2`);
                  }
                  if (doc.tax_return_count > 0) {
                    linkedBadges.push(`${doc.tax_return_count} 1040`);
                  }
                  if (doc.bill_payment_count > 0) {
                    linkedBadges.push(`${doc.bill_payment_count} bill`);
                  }
                  if (doc.balance_snapshot_count > 0) {
                    linkedBadges.push(`${doc.balance_snapshot_count} balance`);
                  }

                  return (
                    <tr
                      key={doc.id}
                      className={`transition hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
                        selectedItem?.id === doc.id ? 'bg-indigo-500/10' : ''
                      }`}
                    >
                      <td className="px-4 py-3 font-medium">
                        <button
                          type="button"
                          onClick={() => void openVaultItem(doc)}
                          className="text-left text-indigo-500 hover:underline dark:text-indigo-400"
                        >
                          {doc.original_filename}
                        </button>
                        <div className="text-[11px] text-slate-500">
                          {doc.account_name ? `${doc.account_name} • ` : ''}
                          {formatBytes(doc.file_size_bytes)} • {doc.parser_used}
                        </div>
                      </td>
                      <td className="px-4 py-3 whitespace-nowrap">
                        <span
                          className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                            KIND_BADGE_CLASSES[doc.document_kind] ?? KIND_BADGE_CLASSES.unknown
                          }`}
                        >
                          {kindLabel(doc.document_kind)}
                        </span>
                      </td>
                      <td className="px-4 py-3 font-mono-num whitespace-nowrap text-slate-500">
                        <div>{doc.statement_date ?? doc.created_at.slice(0, 10)}</div>
                        <div className="text-[10px] text-slate-500/80">
                          {doc.statement_date ? 'Statement' : 'Ingested'}
                        </div>
                      </td>
                      <td className="px-4 py-3">
                        {linkedBadges.length === 0 ? (
                          <span className="text-slate-500">—</span>
                        ) : (
                          <div className="flex flex-wrap gap-1">
                            {linkedBadges.map((b) => (
                              <span
                                key={b}
                                className="rounded-md bg-slate-100 px-2 py-0.5 font-mono-num text-[10px] font-medium text-slate-600 dark:bg-slate-800 dark:text-slate-300"
                              >
                                {b}
                              </span>
                            ))}
                          </div>
                        )}
                      </td>
                      <td className="px-4 py-3">
                        <span
                          className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold capitalize ${
                            doc.status === 'committed'
                              ? 'bg-emerald-500/15 text-emerald-500'
                              : doc.status === 'staged'
                                ? 'bg-indigo-500/15 text-indigo-400'
                                : doc.status === 'error'
                                  ? 'bg-rose-500/15 text-rose-400'
                                  : 'bg-slate-500/15 text-slate-400'
                          }`}
                        >
                          {doc.status}
                        </span>
                      </td>
                      <td className="px-4 py-3 text-right whitespace-nowrap">
                        <div className="inline-flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => void openVaultItem(doc)}
                            className="rounded-lg bg-indigo-500/10 px-2.5 py-1 font-semibold text-indigo-400 hover:bg-indigo-500/20"
                          >
                            View
                          </button>
                          <a
                            href={`/api/v1/inbox/${doc.id}/file?download=true`}
                            download={doc.original_filename}
                            title="Download original file"
                            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                          >
                            <Download className="h-3.5 w-3.5" />
                          </a>
                          <button
                            type="button"
                            onClick={() => void handleDelete(doc)}
                            title="Delete permanently"
                            className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
