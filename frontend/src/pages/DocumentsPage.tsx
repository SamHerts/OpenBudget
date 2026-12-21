import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  FolderOpen,
  FolderSync,
  HardDrive,
  ListPlus,
  RefreshCw,
  RotateCcw,
  Search,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import { currentMonthKey } from '../lib/format';
import type {
  Account,
  ActivityImportReport,
  BillStatusItem,
  Category,
  CommitResult,
  DocumentRecord,
  DocumentsStatusTab,
  DocumentsViewIntent,
  DocumentVaultItem,
  DocumentVaultResponse,
  PageKey,
  TransactionsFilterIntent,
} from '../lib/types';
import { FileDropzone } from '../components/FileDropzone';
import type { SortDir } from '../components/inbox/SortableHeader';
import { DeleteDocumentModal } from '../components/documents/DeleteDocumentModal';
import { DocumentDetailPanel } from '../components/documents/DocumentDetailPanel';
import { DocumentRecordsPane } from '../components/documents/DocumentRecordsPane';
import { DocumentReviewPane } from '../components/documents/DocumentReviewPane';
import { DocumentTable, type DocumentSortKey } from '../components/documents/DocumentTable';
import { StatementActivityModal } from '../components/documents/StatementActivityModal';
import {
  formatBytes,
  KIND_LABELS,
  needsReview,
  plural,
} from '../components/documents/documentMeta';

interface DocumentsPageProps {
  viewIntent?: DocumentsViewIntent | null;
  intentVersion?: number;
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
  onNavigate?: (page: PageKey) => void;
  /** Documents awaiting review, as known by the app shell. */
  pendingCount?: number;
  onDataChanged?: () => void;
}

type Banner = { tone: 'info' | 'error'; text: string };

const PAGE_SIZE = 100;

const STATUS_TABS: { key: DocumentsStatusTab; label: string }[] = [
  { key: 'needs_review', label: 'Needs review' },
  { key: 'committed', label: 'Committed' },
  { key: 'discarded', label: 'Discarded' },
  { key: 'all', label: 'All' },
];

function normalizeStatus(status?: DocumentsViewIntent['status']): DocumentsStatusTab | undefined {
  return status === 'staged' || status === 'error' ? 'needs_review' : status;
}

/** Vault row built from a full record, for documents that fall outside the current filters. */
function itemFromRecord(doc: DocumentRecord, accounts: Account[]): DocumentVaultItem {
  return {
    id: doc.id,
    original_filename: doc.original_filename,
    mime_type: doc.mime_type,
    file_size_bytes: doc.file_size_bytes,
    sha256: doc.sha256,
    source: doc.source,
    document_kind: doc.document_kind,
    parser_used: doc.parser_used,
    account_id: doc.account_id,
    account_name: accounts.find((a) => a.id === doc.account_id)?.name ?? null,
    status: doc.status,
    error_message: doc.error_message,
    statement_date: doc.statement_date,
    committed_at: doc.committed_at,
    created_at: doc.created_at,
    has_extracted_text: doc.extracted_text ? 1 : 0,
    transaction_count: 0,
    balance_snapshot_count: 0,
    paystub_count: 0,
    bill_payment_count: 0,
    mortgage_statement_count: 0,
    investment_statement_count: 0,
    w2_count: 0,
    tax_return_count: 0,
    staged_payload_json: doc.staged_payload_json,
  };
}

function reviewCount(vault: DocumentVaultResponse | null): number {
  return (vault?.summary.by_status ?? [])
    .filter((s) => needsReview(s.status))
    .reduce((sum, s) => sum + s.count, 0);
}

const selectClass =
  'rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100';

export function DocumentsPage({
  viewIntent,
  intentVersion = 0,
  onOpenTransactions,
  onNavigate,
  pendingCount = 0,
  onDataChanged,
}: DocumentsPageProps) {
  // ── Reference data ────────────────────────────────────────────────
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [bills, setBills] = useState<BillStatusItem[]>([]);

  useEffect(() => {
    void Promise.all([
      api.listAccounts(),
      api.listCategories(),
      api.listBills(currentMonthKey()),
    ])
      .then(([a, c, b]) => {
        setAccounts(a);
        setCategories(c);
        setBills(b);
      })
      .catch(() => {
        // non-blocking: editors degrade to empty pickers
      });
  }, []);

  // ── Filters ───────────────────────────────────────────────────────
  const [statusTab, setStatusTab] = useState<DocumentsStatusTab>(
    () => normalizeStatus(viewIntent?.status) ?? (pendingCount > 0 ? 'needs_review' : 'all')
  );
  const [search, setSearch] = useState(() => viewIntent?.search ?? '');
  const [debouncedSearch, setDebouncedSearch] = useState(() => viewIntent?.search ?? '');
  const [kindFilter, setKindFilter] = useState(() => viewIntent?.documentKind ?? 'all');
  const [yearFilter, setYearFilter] = useState('all');
  const [accountFilter, setAccountFilter] = useState('all');
  const [offset, setOffset] = useState(0);
  const [sortKey, setSortKey] = useState<DocumentSortKey>('date');
  const [sortDir, setSortDir] = useState<SortDir>('desc');
  const [reloadToken, setReloadToken] = useState(0);
  const reload = () => setReloadToken((t) => t + 1);

  useEffect(() => {
    if (search === '') {
      setDebouncedSearch('');
      return;
    }
    const t = window.setTimeout(() => setDebouncedSearch(search), 200);
    return () => window.clearTimeout(t);
  }, [search]);

  const handleSort = (key: DocumentSortKey) => {
    if (key === sortKey) {
      setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
    } else {
      setSortKey(key);
      setSortDir(key === 'date' || key === 'added' || key === 'size' ? 'desc' : 'asc');
    }
    setOffset(0);
  };

  const hasActiveFilters =
    search.trim() !== '' || kindFilter !== 'all' || yearFilter !== 'all' || accountFilter !== 'all';

  const resetFilters = () => {
    setSearch('');
    setDebouncedSearch('');
    setKindFilter('all');
    setYearFilter('all');
    setAccountFilter('all');
    setOffset(0);
  };

  // ── Banner ────────────────────────────────────────────────────────
  const [banner, setBanner] = useState<Banner | null>(null);
  const notify = useCallback((tone: Banner['tone'], text: string) => setBanner({ tone, text }), []);

  // ── Selection ─────────────────────────────────────────────────────
  const [selectedItem, setSelectedItem] = useState<DocumentVaultItem | null>(null);
  const [detail, setDetail] = useState<DocumentRecord | null>(null);
  const [detailRevision, setDetailRevision] = useState(0);
  const detailSeqRef = useRef(0);
  const selectedIdRef = useRef<string | null>(null);
  selectedIdRef.current = selectedItem?.id ?? null;
  /** Set once the user closes the panel, so the queue stops auto-opening the next item. */
  const userDismissedRef = useRef(false);
  const pendingDocIdRef = useRef<string | undefined>(viewIntent?.documentId);
  const panelRef = useRef<HTMLDivElement>(null);
  const scrollOnSelectRef = useRef(false);
  const accountsRef = useRef(accounts);
  accountsRef.current = accounts;

  const showDetail = useCallback((doc: DocumentRecord) => {
    detailSeqRef.current++;
    setDetail(doc);
    setDetailRevision((r) => r + 1);
  }, []);

  const loadDetail = useCallback(
    async (id: string) => {
      const seq = ++detailSeqRef.current;
      try {
        const doc = await api.getDocument(id);
        if (seq !== detailSeqRef.current) return;
        setDetail(doc);
        setDetailRevision((r) => r + 1);
      } catch (err) {
        if (seq === detailSeqRef.current) {
          notify('error', err instanceof Error ? err.message : 'Failed loading document');
        }
      }
    },
    [notify]
  );

  const select = useCallback(
    (item: DocumentVaultItem, opts?: { scroll?: boolean }) => {
      userDismissedRef.current = false;
      if (selectedIdRef.current !== item.id) setDetail(null);
      setSelectedItem(item);
      scrollOnSelectRef.current = Boolean(opts?.scroll);
      void loadDetail(item.id);
    },
    [loadDetail]
  );

  const clearSelection = useCallback(() => {
    detailSeqRef.current++;
    setSelectedItem(null);
    setDetail(null);
  }, []);

  useEffect(() => {
    if (selectedItem && scrollOnSelectRef.current) {
      scrollOnSelectRef.current = false;
      panelRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
  }, [selectedItem?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // ── Listing ───────────────────────────────────────────────────────
  const [vault, setVault] = useState<DocumentVaultResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const loadSeqRef = useRef(0);

  /**
   * Fetch the current page and reconcile the open document with it.
   * `advanceFrom` opens the review item now at that queue position (after commit/discard).
   */
  const loadVault = useCallback(
    async (opts?: { advanceFrom?: number }) => {
      const seq = ++loadSeqRef.current;
      setLoading(true);
      try {
        const res = await api.listDocumentVault({
          status: statusTab === 'all' ? undefined : statusTab,
          kind: kindFilter === 'all' ? undefined : kindFilter,
          account_id: accountFilter === 'all' ? undefined : accountFilter,
          year: yearFilter === 'all' ? undefined : yearFilter,
          search: debouncedSearch.trim() || undefined,
          limit: PAGE_SIZE,
          offset,
          sort: sortKey,
          dir: sortDir,
        });
        if (seq !== loadSeqRef.current) return null;
        setVault(res);

        const queue = res.items.filter((d) => needsReview(d.status));
        const targetId = pendingDocIdRef.current;
        if (targetId) {
          pendingDocIdRef.current = undefined;
          const match = res.items.find((d) => d.id === targetId);
          if (match) {
            select(match, { scroll: true });
          } else {
            // Outside the current filters: open it directly so deep links always work.
            try {
              const doc = await api.getDocument(targetId);
              if (seq === loadSeqRef.current) {
                userDismissedRef.current = false;
                setSelectedItem(itemFromRecord(doc, accountsRef.current));
                showDetail(doc);
              }
            } catch {
              // target no longer exists
            }
          }
        } else if (opts?.advanceFrom !== undefined) {
          const next = queue[Math.min(opts.advanceFrom, queue.length - 1)];
          if (next) select(next);
          else clearSelection();
        } else if (selectedIdRef.current) {
          // Keep the open document; pick up fresh counts/status if it's on this page.
          const fresh = res.items.find((d) => d.id === selectedIdRef.current);
          if (fresh) setSelectedItem(fresh);
        } else if (statusTab === 'needs_review' && !userDismissedRef.current && queue.length > 0) {
          select(queue[0]);
        }
        return res;
      } catch (err) {
        if (seq === loadSeqRef.current) {
          notify('error', err instanceof Error ? err.message : 'Failed loading documents');
        }
        return null;
      } finally {
        if (seq === loadSeqRef.current) setLoading(false);
      }
    },
    [
      statusTab,
      kindFilter,
      accountFilter,
      yearFilter,
      debouncedSearch,
      offset,
      sortKey,
      sortDir,
      select,
      clearSelection,
      showDetail,
      notify,
    ]
  );

  useEffect(() => {
    void loadVault();
  }, [loadVault, reloadToken]);

  // Deep links (AI navigation, other pages) reset the view.
  const lastVersionRef = useRef(intentVersion);
  useEffect(() => {
    if (lastVersionRef.current === intentVersion) return;
    lastVersionRef.current = intentVersion;
    setStatusTab(
      normalizeStatus(viewIntent?.status) ?? (pendingCount > 0 ? 'needs_review' : 'all')
    );
    setSearch(viewIntent?.search ?? '');
    setDebouncedSearch(viewIntent?.search ?? '');
    setKindFilter(viewIntent?.documentKind ?? 'all');
    setYearFilter('all');
    setAccountFilter('all');
    setOffset(0);
    pendingDocIdRef.current = viewIntent?.documentId;
    userDismissedRef.current = false;
    clearSelection();
    reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [intentVersion, viewIntent]);

  const items = useMemo(() => vault?.items ?? [], [vault]);
  const reviewQueue = useMemo(() => items.filter((d) => needsReview(d.status)), [items]);
  const needsReviewTotal = vault ? reviewCount(vault) : pendingCount;

  const changeTab = (tab: DocumentsStatusTab) => {
    if (tab === statusTab) return;
    setStatusTab(tab);
    setOffset(0);
    userDismissedRef.current = false;
    clearSelection();
  };

  const changeFilter = (setter: (v: string) => void) => (value: string) => {
    setter(value);
    setOffset(0);
  };

  // ── Intake actions ────────────────────────────────────────────────
  const [busy, setBusy] = useState<null | 'upload' | 'scan' | 'reparse-all'>(null);

  /** Show the review queue, optionally opening a specific document. */
  const goToReviewQueue = (openId?: string) => {
    pendingDocIdRef.current = openId;
    userDismissedRef.current = false;
    if (statusTab !== 'needs_review') {
      setStatusTab('needs_review');
      clearSelection();
    }
    resetFilters();
    reload();
  };

  const handleUpload = async (files: File[]) => {
    setBusy('upload');
    setBanner(null);
    try {
      const results = await api.uploadDocuments(files);
      const ok = results.filter((r) => r.document).map((r) => r.document!);
      const errs = results.filter((r) => r.error).map((r) => `${r.filename}: ${r.error}`);
      if (errs.length > 0) {
        notify(
          'error',
          `${ok.length > 0 ? `Staged ${plural(ok.length, 'file')}, but ` : ''}${errs.join(' | ')}`
        );
      } else {
        notify('info', `Staged ${plural(ok.length, 'document')} for review.`);
      }
      if (ok.length > 0) goToReviewQueue(ok[0].id);
      onDataChanged?.();
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Upload failed');
    } finally {
      setBusy(null);
    }
  };

  const handleScanFolder = async () => {
    setBusy('scan');
    setBanner(null);
    try {
      const res = await api.scanInboxFolder();
      notify(
        'info',
        `Scanned ${res.inbox_dir} — found ${plural(res.ingested, 'new file')}.`
      );
      if (res.ingested > 0) goToReviewQueue();
      onDataChanged?.();
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Folder scan failed');
    } finally {
      setBusy(null);
    }
  };

  const [activityOpen, setActivityOpen] = useState(false);
  const handleActivityImported = (report: ActivityImportReport) => {
    setActivityOpen(false);
    notify(
      'info',
      `Added ${plural(report.transactions_inserted, 'transaction')} from statement activity` +
        (report.transfers_linked > 0
          ? ` and linked ${plural(report.transfers_linked, 'transfer')}.`
          : '.')
    );
    if (selectedIdRef.current) void loadDetail(selectedIdRef.current);
    reload();
    onDataChanged?.();
  };

  const handleReparseAll = async () => {
    setBusy('reparse-all');
    setBanner(null);
    try {
      const res = await api.reparseAllStaged();
      notify(
        'info',
        `Re-parsed ${plural(res.reparsed, 'staged document')} with the latest parsers and learned merchant memory.`
      );
      if (selectedIdRef.current) void loadDetail(selectedIdRef.current);
      reload();
      onDataChanged?.();
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Re-parse failed');
    } finally {
      setBusy(null);
    }
  };

  // ── Review outcomes ───────────────────────────────────────────────
  /** After a document leaves the queue, move to the next one (queue view) or show its new state. */
  const afterReviewed = async (id: string) => {
    const idx = reviewQueue.findIndex((d) => d.id === id);
    const res = await loadVault(
      statusTab === 'needs_review' ? { advanceFrom: Math.max(idx, 0) } : undefined
    );
    if (statusTab !== 'needs_review') void loadDetail(id);
    onDataChanged?.();
    return res ? reviewCount(res) : null;
  };

  const handleCommitted = async (result: CommitResult) => {
    const extras = [
      result.balance_snapshot_recorded ? 'balance snapshot' : null,
      result.paystub_id ? 'paystub' : null,
      result.bill_payment_id ? 'bill' : null,
      result.mortgage_statement_id ? 'mortgage statement' : null,
      result.investment_statement_id ? 'investment statement' : null,
      result.w2_id ? 'W-2' : null,
      result.tax_return_id ? 'Form 1040' : null,
    ].filter(Boolean);
    const remaining = await afterReviewed(result.document_id);
    const imported =
      result.transactions_inserted > 0 || result.transactions_skipped > 0
        ? `Imported ${plural(result.transactions_inserted, 'transaction')}${
            result.transactions_skipped > 0
              ? ` (skipped ${result.transactions_skipped} duplicate${result.transactions_skipped === 1 ? '' : 's'})`
              : ''
          }`
        : 'Committed';
    const tail =
      remaining === null
        ? ''
        : remaining === 0
          ? ' All caught up!'
          : ` ${remaining} left to review.`;
    notify(
      'info',
      `${imported}${extras.length > 0 ? ` + recorded ${extras.join(', ')}` : ''}.${tail}`
    );
  };

  const handleDiscard = async (id: string) => {
    try {
      await api.discardDocument(id);
      const remaining = await afterReviewed(id);
      notify(
        'info',
        `Discarded — the file stays in the archive.${
          remaining ? ` ${remaining} left to review.` : ''
        }`
      );
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Discard failed');
    }
  };

  const handleReparsed = (doc: DocumentRecord) => {
    showDetail(doc);
    setSelectedItem((cur) =>
      cur && cur.id === doc.id
        ? {
            ...cur,
            document_kind: doc.document_kind,
            parser_used: doc.parser_used,
            status: doc.status,
            statement_date: doc.statement_date,
            error_message: doc.error_message,
            staged_payload_json: doc.staged_payload_json,
          }
        : cur
    );
    void loadVault();
  };

  // ── Processed-document actions ────────────────────────────────────
  const [savingAccount, setSavingAccount] = useState(false);

  const handleChangeAccount = async (item: DocumentVaultItem, accountId: string) => {
    setSavingAccount(true);
    try {
      const updated = await api.updateDocument(item.id, { account_id: accountId || null });
      setSelectedItem((cur) =>
        cur && cur.id === item.id
          ? {
              ...cur,
              account_id: updated.account_id,
              account_name: accounts.find((a) => a.id === updated.account_id)?.name ?? null,
            }
          : cur
      );
      void loadVault();
      onDataChanged?.();
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Failed updating account');
    } finally {
      setSavingAccount(false);
    }
  };

  const handleReimport = async (item: DocumentVaultItem) => {
    const linked = item.status === 'committed';
    if (
      !window.confirm(
        `Reimport "${item.original_filename}"?\n\n${
          linked ? 'Records created from this document will be removed and the' : 'The'
        } file will be re-parsed so you can review and commit it again.`
      )
    ) {
      return;
    }
    try {
      const res = await api.reimportDocument(item.id);
      notify(
        'info',
        `${
          res.deleted_records.total > 0
            ? `Removed ${plural(res.deleted_records.total, 'record')}. `
            : ''
        }"${item.original_filename}" is ready for review.`
      );
      // Keep it open; the panel switches to the review workspace.
      setSelectedItem({ ...itemFromRecord(res.document, accounts), account_name: item.account_name });
      showDetail(res.document);
      if (statusTab === 'committed' || statusTab === 'discarded') {
        setStatusTab('needs_review');
        setOffset(0);
      } else {
        reload();
      }
      onDataChanged?.();
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Reimport failed');
    }
  };

  // ── Delete ────────────────────────────────────────────────────────
  const [deleteTarget, setDeleteTarget] = useState<DocumentVaultItem | null>(null);
  const [deleting, setDeleting] = useState(false);

  const handleConfirmDelete = async (deleteRecords: boolean) => {
    if (!deleteTarget) return;
    const target = deleteTarget;
    setDeleting(true);
    try {
      const res = await api.deleteDocument(target.id, { deleteRecords });
      setDeleteTarget(null);
      const wasOpen = selectedIdRef.current === target.id;
      const idx = reviewQueue.findIndex((d) => d.id === target.id);
      if (wasOpen && !(statusTab === 'needs_review' && idx >= 0)) clearSelection();
      await loadVault(wasOpen && statusTab === 'needs_review' && idx >= 0 ? { advanceFrom: idx } : undefined);
      notify(
        'info',
        res.deleted_records.total > 0
          ? `Deleted "${target.original_filename}" and ${plural(res.deleted_records.total, 'linked record')}.`
          : `Deleted "${target.original_filename}".`
      );
      onDataChanged?.();
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Delete failed');
    } finally {
      setDeleting(false);
    }
  };

  // ── Render helpers ────────────────────────────────────────────────
  const tabCount = (tab: DocumentsStatusTab): number => {
    if (!vault) return tab === 'needs_review' ? pendingCount : 0;
    if (tab === 'all') return vault.summary.total_count;
    if (tab === 'needs_review') return needsReviewTotal;
    return vault.summary.by_status.find((s) => s.status === tab)?.count ?? 0;
  };

  const selectedIndex = selectedItem ? items.findIndex((d) => d.id === selectedItem.id) : -1;
  const step = (delta: number) => {
    if (selectedIndex < 0 || items.length === 0) return;
    select(items[(selectedIndex + delta + items.length) % items.length]);
  };

  const emptyMessage = hasActiveFilters
    ? 'No documents match your filters.'
    : statusTab === 'needs_review'
      ? 'All caught up — nothing is waiting for review. Drop files above to import more.'
      : statusTab === 'all'
        ? 'No documents yet. Drop statements, CSV/OFX exports, bills, or paystubs above to get started.'
        : `No ${statusTab} documents.`;

  const totalPages = vault ? Math.max(1, Math.ceil(vault.total / PAGE_SIZE)) : 1;
  const currentPage = Math.floor(offset / PAGE_SIZE) + 1;

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Documents</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Upload statements, bills, CSV/OFX exports, paystubs, and tax forms — review what was
            parsed, commit it to your ledger, and keep the originals on file.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2 text-xs">
          {vault && (
            <>
              <span className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 dark:border-slate-800 dark:bg-slate-900">
                <FolderOpen className="h-4 w-4 text-indigo-400" />
                <span className="font-mono-num font-semibold">{vault.summary.total_count}</span>
                <span className="text-slate-500">files</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 dark:border-slate-800 dark:bg-slate-900">
                <HardDrive className="h-4 w-4 text-emerald-400" />
                <span className="font-mono-num font-semibold">
                  {formatBytes(vault.summary.total_bytes)}
                </span>
              </span>
            </>
          )}
          {needsReviewTotal > 0 && (
            <button
              type="button"
              onClick={() => void handleReparseAll()}
              disabled={busy !== null}
              title="Re-run the parsers on every document awaiting review"
              className="inline-flex items-center gap-2 rounded-xl border border-indigo-500/40 bg-indigo-500/10 px-3.5 py-2 font-semibold text-indigo-500 hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
            >
              <RefreshCw className={`h-4 w-4 ${busy === 'reparse-all' ? 'animate-spin' : ''}`} />
              {busy === 'reparse-all' ? 'Re-parsing…' : 'Re-parse pending'}
            </button>
          )}
          <button
            type="button"
            onClick={() => setActivityOpen(true)}
            disabled={busy !== null}
            title="Add the transfers, deposits and interest listed in statements imported as balances only"
            className="inline-flex items-center gap-2 rounded-xl border border-slate-300 bg-white px-3.5 py-2 font-semibold hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <ListPlus className="h-4 w-4" />
            Import statement activity
          </button>
          <button
            type="button"
            onClick={() => void handleScanFolder()}
            disabled={busy !== null}
            title="Import new files from the watched inbox folder"
            className="inline-flex items-center gap-2 rounded-xl border border-slate-300 bg-white px-3.5 py-2 font-semibold hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <FolderSync className={`h-4 w-4 ${busy === 'scan' ? 'animate-spin' : ''}`} />
            Scan folder
          </button>
        </div>
      </div>

      <FileDropzone onFilesSelected={handleUpload} uploading={busy === 'upload'} compact />

      {banner && (
        <div
          role={banner.tone === 'error' ? 'alert' : 'status'}
          className={`flex items-start justify-between gap-3 rounded-xl border px-4 py-2.5 text-xs ${
            banner.tone === 'error'
              ? 'border-rose-500/30 bg-rose-500/10 text-rose-500 dark:text-rose-400'
              : 'border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400'
          }`}
        >
          <span>{banner.text}</span>
          <button
            type="button"
            onClick={() => setBanner(null)}
            aria-label="Dismiss"
            className="rounded p-0.5 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Open document */}
      {selectedItem && (
        <DocumentDetailPanel
          ref={panelRef}
          item={selectedItem}
          detail={detail?.id === selectedItem.id ? detail : null}
          position={selectedIndex >= 0 ? { index: selectedIndex, total: items.length } : null}
          onPrev={() => step(-1)}
          onNext={() => step(1)}
          onClose={() => {
            userDismissedRef.current = true;
            clearSelection();
          }}
          onDelete={() => setDeleteTarget(selectedItem)}
        >
          {needsReview(selectedItem.status) ? (
            detail?.id === selectedItem.id ? (
              <DocumentReviewPane
                key={`${detail.id}:${detailRevision}`}
                doc={detail}
                accounts={accounts}
                categories={categories}
                bills={bills}
                onAccountsChanged={setAccounts}
                onReparsed={handleReparsed}
                onCommitted={(r) => void handleCommitted(r)}
                onDiscard={() => void handleDiscard(detail.id)}
                notify={notify}
              />
            ) : (
              <div className="flex h-40 items-center justify-center">
                <div className="h-6 w-6 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
              </div>
            )
          ) : (
            <DocumentRecordsPane
              item={selectedItem}
              accounts={accounts}
              savingAccount={savingAccount}
              onChangeAccount={(id) => void handleChangeAccount(selectedItem, id)}
              onReimport={() => void handleReimport(selectedItem)}
              onOpenTransactions={onOpenTransactions}
              onNavigate={onNavigate}
            />
          )}
        </DocumentDetailPanel>
      )}

      {/* Library */}
      <div
        data-ai-target="documents-list"
        className="rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 px-4 py-3 dark:border-slate-800">
          <div role="tablist" className="inline-flex gap-1 rounded-xl bg-slate-100/80 p-1 dark:bg-slate-950/60">
            {STATUS_TABS.map(({ key, label }) => {
              const active = statusTab === key;
              const count = tabCount(key);
              return (
                <button
                  key={key}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => changeTab(key)}
                  className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                    active
                      ? 'bg-white text-indigo-600 shadow-sm dark:bg-slate-800 dark:text-indigo-300'
                      : 'text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
                  }`}
                >
                  {label}
                  <span
                    className={`rounded-full px-1.5 py-0.5 font-mono-num text-[10px] ${
                      key === 'needs_review' && count > 0
                        ? 'bg-indigo-600 text-white'
                        : 'bg-slate-200 text-slate-600 dark:bg-slate-800 dark:text-slate-400'
                    }`}
                  >
                    {count}
                  </span>
                </button>
              );
            })}
          </div>
          <span className="text-xs text-slate-500">
            {vault ? plural(vault.total, 'document') : 'Loading…'}
            {loading && vault ? ' • refreshing…' : ''}
          </span>
        </div>

        <div className="grid gap-2 border-b border-slate-200 px-4 py-3 dark:border-slate-800 md:grid-cols-12">
          <div className="relative md:col-span-5">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
            <input
              type="search"
              placeholder="Search filename, account, parser, or text inside files…"
              value={search}
              onChange={(e) => changeFilter(setSearch)(e.target.value)}
              className="w-full rounded-xl border border-slate-300 bg-white py-2 pl-9 pr-3 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
          </div>
          <select
            value={kindFilter}
            onChange={(e) => changeFilter(setKindFilter)(e.target.value)}
            aria-label="Filter by document type"
            className={`${selectClass} md:col-span-2`}
          >
            <option value="all">All types</option>
            {Object.entries(KIND_LABELS).map(([k, label]) => {
              const n = vault?.summary.by_kind.find((s) => s.kind === k)?.count;
              return (
                <option key={k} value={k}>
                  {label}
                  {n ? ` (${n})` : ''}
                </option>
              );
            })}
          </select>
          <select
            value={yearFilter}
            onChange={(e) => changeFilter(setYearFilter)(e.target.value)}
            aria-label="Filter by year"
            className={`${selectClass} md:col-span-2`}
          >
            <option value="all">All years</option>
            {(vault?.summary.years ?? []).map((yr) => (
              <option key={yr} value={yr}>
                {yr}
              </option>
            ))}
          </select>
          <div className="flex gap-2 md:col-span-3">
            <select
              value={accountFilter}
              onChange={(e) => changeFilter(setAccountFilter)(e.target.value)}
              aria-label="Filter by account"
              className={`${selectClass} min-w-0 flex-1`}
            >
              <option value="all">All accounts</option>
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
            {hasActiveFilters && (
              <button
                type="button"
                onClick={resetFilters}
                title="Reset filters"
                className="inline-flex shrink-0 items-center gap-1 rounded-xl px-2.5 text-xs font-medium text-indigo-500 hover:bg-indigo-500/10 dark:text-indigo-400"
              >
                <RotateCcw className="h-3.5 w-3.5" />
                Reset
              </button>
            )}
          </div>
        </div>

        <DocumentTable
          items={items}
          loading={loading}
          emptyMessage={emptyMessage}
          selectedId={selectedItem?.id ?? null}
          sortKey={sortKey}
          sortDir={sortDir}
          onSort={handleSort}
          onSelect={(item) => select(item, { scroll: true })}
          onDelete={setDeleteTarget}
        />

        {totalPages > 1 && (
          <div className="flex items-center justify-end gap-2 border-t border-slate-200 px-4 py-3 text-xs dark:border-slate-800">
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

      <DeleteDocumentModal
        target={deleteTarget}
        deleting={deleting}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={(withRecords) => void handleConfirmDelete(withRecords)}
      />
      <StatementActivityModal
        open={activityOpen}
        onClose={() => setActivityOpen(false)}
        onImported={handleActivityImported}
      />
    </div>
  );
}
