import { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertCircle,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Eye,
  FileCode2,
  FileText,
  FolderSync,
  RefreshCw,
  Sparkles,
  XCircle,
} from 'lucide-react';
import { api } from '../lib/api';
import { useAiStatus } from '../lib/aiContext';
import { accountTypeLabel, currentMonthKey } from '../lib/format';
import type {
  Account,
  BillStatusItem,
  Category,
  CsvMappingConfig,
  DocumentRecord,
  ParsedDocument,
} from '../lib/types';
import { FileDropzone } from '../components/FileDropzone';
import { CsvColumnMapper } from '../components/inbox/CsvColumnMapper';
import { StagedTransactionsEditor } from '../components/inbox/StagedTransactionsEditor';
import { StagedPaystubEditor } from '../components/inbox/StagedPaystubEditor';
import { StagedMortgageEditor } from '../components/inbox/StagedMortgageEditor';
import {
  StagedBillEditor,
  StagedTaxReturnEditor,
  StagedW2Editor,
} from '../components/inbox/StagedTaxEditor';
import { DocumentQueue } from '../components/inbox/DocumentQueue';

interface InboxPageProps {
  initialStatus?: 'staged' | 'committed' | 'error';
  initialDocumentId?: string;
  intentVersion?: number;
  onDataChanged: () => void;
}

export function InboxPage({
  initialStatus,
  initialDocumentId,
  intentVersion = 0,
  onDataChanged,
}: InboxPageProps) {
  const { aiStatus } = useAiStatus();
  const [docs, setDocs] = useState<DocumentRecord[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [bills, setBills] = useState<BillStatusItem[]>([]);
  const [filterStatus, setFilterStatus] = useState<string>(
    () => initialStatus ?? (initialDocumentId ? 'all' : 'staged')
  );

  const pendingDocIdRef = useRef<string | undefined>(initialDocumentId);
  useEffect(() => {
    if (initialStatus) {
      setFilterStatus(initialStatus);
    } else if (initialDocumentId) {
      setFilterStatus('all');
    }
    pendingDocIdRef.current = initialDocumentId;
  }, [initialStatus, initialDocumentId, intentVersion]);

  const [uploading, setUploading] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [reparsingAll, setReparsingAll] = useState(false);
  const [creatingAccount, setCreatingAccount] = useState(false);
  const [banner, setBanner] = useState<{ tone: 'info' | 'error'; text: string } | null>(null);

  // Selected document for split-pane Staging Review
  const [selectedDoc, setSelectedDoc] = useState<DocumentRecord | null>(null);
  const [payload, setPayload] = useState<ParsedDocument | null>(null);
  const [selectedAccountId, setSelectedAccountId] = useState<string>('');
  const [recordBalance, setRecordBalance] = useState(true);
  const [depositAccountId, setDepositAccountId] = useState<string>('');
  const [createPaystubTx, setCreatePaystubTx] = useState(false);
  const [previewMode, setPreviewMode] = useState<'file' | 'text'>('file');
  const [showCsvMapper, setShowCsvMapper] = useState(false);
  const [committing, setCommitting] = useState(false);
  const [assisting, setAssisting] = useState(false);

  const userDismissedRef = useRef(false);
  const selectedDocIdRef = useRef<string | null>(null);
  selectedDocIdRef.current = selectedDoc?.id ?? null;

  const openDocument = useCallback(
    (doc: DocumentRecord, acctListOverride?: Account[]) => {
      userDismissedRef.current = false;
      const acctList = acctListOverride ?? accounts;
      let parsed: ParsedDocument | null = null;
      if (doc.staged_payload_json) {
        try {
          parsed = JSON.parse(doc.staged_payload_json) as ParsedDocument;
        } catch {
          parsed = null;
        }
      }

      setSelectedDoc(doc);
      setPayload(parsed);
      setSelectedAccountId(
        doc.account_id && acctList.some((a) => a.id === doc.account_id) ? doc.account_id : ''
      );
      const checking = acctList.find((a) => a.account_type === 'checking');
      const savings = acctList.find((a) => a.account_type === 'savings');
      setDepositAccountId(checking?.id ?? savings?.id ?? '');
      setPreviewMode(doc.mime_type === 'application/pdf' ? 'file' : 'text');
      setShowCsvMapper(false);
    },
    [accounts]
  );

  const loadAll = useCallback(
    async (opts?: { autoSelectNext?: boolean; previousIndex?: number }) => {
      const [d, a, c, b] = await Promise.all([
        api.listDocuments(filterStatus === 'all' ? undefined : filterStatus),
        api.listAccounts(),
        api.listCategories(),
        api.listBills(currentMonthKey()),
      ]);
      setDocs(d);
      setAccounts(a);
      setCategories(c);
      setBills(b);

      if (pendingDocIdRef.current) {
        const target = d.find((item) => item.id === pendingDocIdRef.current);
        pendingDocIdRef.current = undefined;
        if (target) {
          openDocument(target, a);
          return { docs: d, accounts: a };
        }
      }

      const stagedDocs = d.filter((doc) => doc.status === 'staged' || doc.status === 'error');
      if (opts?.autoSelectNext) {
        if (stagedDocs.length > 0) {
          const nextIdx =
            opts.previousIndex !== undefined
              ? Math.min(opts.previousIndex, stagedDocs.length - 1)
              : 0;
          openDocument(stagedDocs[nextIdx], a);
        } else {
          setSelectedDoc(null);
          setPayload(null);
        }
        return { docs: d, accounts: a };
      }

      if (!userDismissedRef.current && filterStatus === 'staged' && stagedDocs.length > 0) {
        const currId = selectedDocIdRef.current;
        const refreshed = currId ? d.find((item) => item.id === currId) : undefined;
        openDocument(refreshed ?? stagedDocs[0], a);
      } else if (filterStatus === 'staged' && stagedDocs.length === 0) {
        setSelectedDoc(null);
        setPayload(null);
      }

      return { docs: d, accounts: a };
    },
    [filterStatus, openDocument]
  );

  useEffect(() => {
    void loadAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filterStatus, intentVersion]);

  const handleUpload = async (files: File[]) => {
    setUploading(true);
    setBanner(null);
    userDismissedRef.current = false;
    try {
      const results = await api.uploadDocuments(files);
      const okDocs = results.filter((r) => r.document).map((r) => r.document!);
      const errs = results.filter((r) => r.error).map((r) => `${r.filename}: ${r.error}`);
      if (errs.length > 0) {
        setBanner({ tone: 'error', text: errs.join(' | ') });
      } else {
        setBanner({
          tone: 'info',
          text: `Staged ${okDocs.length} document${okDocs.length > 1 ? 's' : ''} deterministically.`,
        });
      }
      setFilterStatus('staged');
      const { accounts: freshAccts } = await loadAll();
      onDataChanged();
      if (okDocs.length > 0) openDocument(okDocs[0], freshAccts);
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Upload failed' });
    } finally {
      setUploading(false);
    }
  };

  const handleScanFolder = async () => {
    setScanning(true);
    setBanner(null);
    userDismissedRef.current = false;
    try {
      const res = await api.scanInboxFolder();
      setBanner({
        tone: 'info',
        text: `Scanned ${res.inbox_dir} — ingested ${res.ingested} new file${res.ingested === 1 ? '' : 's'}.`,
      });
      await loadAll({ autoSelectNext: res.ingested > 0 });
      onDataChanged();
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Folder scan failed' });
    } finally {
      setScanning(false);
    }
  };

  const handleReparseAll = async () => {
    setReparsingAll(true);
    setBanner(null);
    userDismissedRef.current = false;
    try {
      const res = await api.reparseAllStaged();
      setBanner({
        tone: 'info',
        text: `Re-parsed ${res.reparsed} staged document${res.reparsed === 1 ? '' : 's'} with the latest deterministic parsers & learned merchant memory.`,
      });
      await loadAll({ autoSelectNext: true });
      onDataChanged();
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Re-parse failed' });
    } finally {
      setReparsingAll(false);
    }
  };

  const handleQuickCreateAccount = async () => {
    if (!payload) return;
    setCreatingAccount(true);
    setBanner(null);
    try {
      const name =
        payload.suggested_account_name ||
        (payload.detected_institution ? `${payload.detected_institution} Account` : 'New Account');
      const acctType = payload.suggested_account_type || 'checking';
      const created = await api.createAccount({
        name,
        institution: payload.detected_institution ?? '',
        account_type: acctType,
        last_four: payload.detected_account_last_four ?? undefined,
        current_balance_cents: payload.ending_balance_cents ?? 0,
      });
      const refreshed = await api.listAccounts();
      setAccounts(refreshed);
      setSelectedAccountId(created.id);
      setBanner({
        tone: 'info',
        text: `Created & linked account "${created.name}" (${accountTypeLabel(created.account_type)}).`,
      });
    } catch (err) {
      setBanner({
        tone: 'error',
        text: err instanceof Error ? err.message : 'Failed creating account',
      });
    } finally {
      setCreatingAccount(false);
    }
  };

  const handleReparse = async (
    forcedKind?: string,
    csvConfig?: CsvMappingConfig,
    saveProfileName?: string
  ) => {
    if (!selectedDoc) return;
    setBanner(null);
    try {
      const updated = await api.reparseDocument(selectedDoc.id, {
        forced_document_kind: forcedKind,
        account_id: selectedAccountId || null,
        save_profile_name: saveProfileName,
        csv_config: csvConfig,
      });
      await loadAll();
      openDocument(updated);
      setBanner({ tone: 'info', text: `Re-parsed using ${updated.parser_used}` });
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Re-parse failed' });
    }
  };

  const handleAiAssist = async () => {
    if (!selectedDoc) return;
    setAssisting(true);
    setBanner(null);
    try {
      const updated = await api.assistParseDocument(selectedDoc.id);
      await loadAll();
      openDocument(updated);
      setBanner({
        tone: 'info',
        text: 'AI Assist extracted fields into staging. Verify carefully before committing.',
      });
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'AI Assist failed' });
    } finally {
      setAssisting(false);
    }
  };

  const stagedQueue = docs.filter((d) => d.status === 'staged' || d.status === 'error');
  const currentQueueIdx = selectedDoc
    ? stagedQueue.findIndex((d) => d.id === selectedDoc.id)
    : -1;

  const handleClassifyStagedRow = async (idx: number, description: string) => {
    if (!payload) return;
    const row = payload.transactions[idx];
    if (!row || !description.trim()) return;
    try {
      const res = await api.classifyPurchase({
        description,
        merchant: row.merchant,
        amount_cents: row.amount_cents,
      });
      if (res.category_id) {
        setPayload((curr) => {
          if (!curr) return curr;
          const next = [...curr.transactions];
          next[idx] = {
            ...next[idx],
            notes: description,
            category_id: res.category_id,
            category_name: res.category_name,
            is_transfer: res.is_transfer,
          };
          return { ...curr, transactions: next };
        });
      }
    } catch {
      // keep existing value
    }
  };

  const handleCommit = async () => {
    if (!selectedDoc || !payload) return;
    setCommitting(true);
    setBanner(null);
    const prevIdx = Math.max(currentQueueIdx, 0);
    try {
      const isPaystub = payload.document_kind === 'paystub' || Boolean(payload.paystub);
      const res = await api.commitDocument(selectedDoc.id, {
        account_id: isPaystub ? depositAccountId || null : selectedAccountId || null,
        payload,
        record_balance_snapshot: recordBalance,
        deposit_account_id: depositAccountId || null,
        create_paystub_deposit_tx: createPaystubTx,
      });
      const extras = [
        res.balance_snapshot_recorded ? 'balance snapshot' : null,
        res.paystub_id ? 'paystub' : null,
        res.bill_payment_id ? 'bill' : null,
        res.mortgage_statement_id ? 'mortgage statement' : null,
        res.w2_id ? 'W-2' : null,
        res.tax_return_id ? 'Form 1040 return' : null,
      ].filter(Boolean);
      const { docs: remaining } = await loadAll({
        autoSelectNext: true,
        previousIndex: prevIdx,
      });
      const leftCount = remaining.filter((d) => d.status === 'staged' || d.status === 'error').length;
      setBanner({
        tone: 'info',
        text: `Committed! ${res.transactions_inserted > 0 ? `Inserted ${res.transactions_inserted} txns (skipped ${res.transactions_skipped} duplicates)` : 'Archived'}${extras.length > 0 ? ` + recorded ${extras.join(', ')}` : ''}.${leftCount === 0 ? ' All caught up!' : ` Loaded next item (${leftCount} remaining).`}`,
      });
      onDataChanged();
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Commit failed' });
    } finally {
      setCommitting(false);
    }
  };

  const handleDiscard = async (id: string) => {
    const prevIdx = Math.max(
      stagedQueue.findIndex((d) => d.id === id),
      0
    );
    try {
      await api.discardDocument(id);
      await loadAll({
        autoSelectNext: selectedDoc?.id === id,
        previousIndex: prevIdx,
      });
      onDataChanged();
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Discard failed' });
    }
  };

  const handleDelete = async (id: string) => {
    const prevIdx = Math.max(
      stagedQueue.findIndex((d) => d.id === id),
      0
    );
    try {
      await api.deleteDocument(id);
      await loadAll({
        autoSelectNext: selectedDoc?.id === id,
        previousIndex: prevIdx,
      });
      onDataChanged();
    } catch (err) {
      setBanner({ tone: 'error', text: err instanceof Error ? err.message : 'Delete failed' });
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Inbox &amp; Statement Staging</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Dump statements, bills, CSV/OFX exports, and paystubs—review parsed output side-by-side
            before committing
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={handleReparseAll}
            disabled={reparsingAll}
            className="inline-flex items-center gap-2 rounded-xl border border-indigo-500/40 bg-indigo-500/10 px-4 py-2 text-xs font-semibold text-indigo-400 hover:bg-indigo-500/20"
          >
            <RefreshCw className={`h-4 w-4 ${reparsingAll ? 'animate-spin' : ''}`} />
            {reparsingAll ? 'Re-parsing...' : 'Re-parse All Staged'}
          </button>
          <button
            onClick={handleScanFolder}
            disabled={scanning}
            className="inline-flex items-center gap-2 rounded-xl border border-slate-300 bg-white px-4 py-2 text-xs font-semibold hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <FolderSync className={`h-4 w-4 ${scanning ? 'animate-spin' : ''}`} />
            Scan Watched Folder
          </button>
        </div>
      </div>

      <FileDropzone onFilesSelected={handleUpload} uploading={uploading} />

      {banner && (
        <div
          className={`rounded-xl border px-4 py-3 text-sm ${
            banner.tone === 'error'
              ? 'border-rose-500/30 bg-rose-500/10 text-rose-400'
              : 'border-emerald-500/30 bg-emerald-500/10 text-emerald-400'
          }`}
        >
          {banner.text}
        </div>
      )}

      {/* Split-Pane Review Workspace when a document is open */}
      {selectedDoc && payload && (
        <div className="rounded-2xl border border-indigo-500/40 bg-white p-5 shadow-xl dark:bg-slate-900">
          <div className="mb-4 flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-4 dark:border-slate-800">
            <div>
              <div className="flex items-center gap-2">
                <FileText className="h-5 w-5 text-indigo-400" />
                <h2 className="text-base font-bold">{selectedDoc.original_filename}</h2>
                <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-semibold uppercase text-indigo-400">
                  {payload.document_kind}
                </span>
              </div>
              <p className="mt-0.5 text-xs text-slate-500">
                Parser: {payload.parser_used}
                {payload.detected_institution ? ` • Institution: ${payload.detected_institution}` : ''}
                {payload.detected_account_last_four
                  ? ` • Last 4: ${payload.detected_account_last_four}`
                  : ''}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {currentQueueIdx >= 0 && stagedQueue.length > 1 && (
                <div className="flex items-center gap-1 rounded-lg border border-slate-300 bg-slate-50 px-1.5 py-0.5 text-[11px] font-medium dark:border-slate-700 dark:bg-slate-950">
                  <button
                    type="button"
                    onClick={() =>
                      openDocument(
                        stagedQueue[(currentQueueIdx - 1 + stagedQueue.length) % stagedQueue.length]
                      )
                    }
                    title="Previous staged document"
                    className="rounded p-1 hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    <ChevronLeft className="h-3.5 w-3.5" />
                  </button>
                  <span className="px-1 font-mono-num">
                    {currentQueueIdx + 1} / {stagedQueue.length}
                  </span>
                  <button
                    type="button"
                    onClick={() =>
                      openDocument(stagedQueue[(currentQueueIdx + 1) % stagedQueue.length])
                    }
                    title="Next staged document"
                    className="rounded p-1 hover:bg-slate-200 dark:hover:bg-slate-800"
                  >
                    <ChevronRight className="h-3.5 w-3.5" />
                  </button>
                </div>
              )}
              {selectedDoc.status !== 'committed' && (
                <>
                  <select
                    value={payload.document_kind}
                    onChange={(e) => void handleReparse(e.target.value)}
                    className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
                  >
                    <option value="statement">Parse as Statement</option>
                    <option value="balance_statement">Parse as Balance Snapshot</option>
                    <option value="mortgage">Parse as Mortgage Statement</option>
                    <option value="paystub">Parse as Paystub</option>
                    <option value="bill">Parse as Monthly Bill</option>
                    <option value="w2">Parse as W-2 (Local Only)</option>
                    <option value="tax_return">Parse as Form 1040 (Local Only)</option>
                  </select>

                  {payload.csv_headers && payload.csv_headers.length > 0 && (
                    <button
                      onClick={() => setShowCsvMapper((v) => !v)}
                      className="rounded-lg border border-slate-300 px-3 py-1.5 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
                    >
                      Map CSV Columns
                    </button>
                  )}

                  {payload.document_kind === 'w2' || payload.document_kind === 'tax_return' ? (
                    <span className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1.5 text-[11px] font-semibold text-emerald-400">
                      100% Local Private (Cloud AI Blocked)
                    </span>
                  ) : (
                    aiStatus?.enabled && (
                      <button
                        onClick={handleAiAssist}
                        disabled={assisting}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-3 py-1.5 text-xs font-semibold text-indigo-400 hover:bg-indigo-500/20"
                      >
                        <Sparkles className="h-3.5 w-3.5" />
                        {assisting ? 'Running AI Assist...' : 'AI Assist'}
                      </button>
                    )
                  )}
                </>
              )}
              <button
                onClick={() => {
                  userDismissedRef.current = true;
                  setSelectedDoc(null);
                  setPayload(null);
                }}
                className="rounded-lg px-2.5 py-1.5 text-xs text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                Close
              </button>
            </div>
          </div>

          {/* Warnings */}
          {payload.warnings.length > 0 && (
            <div className="mb-4 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-400">
              {payload.warnings.map((w, idx) => (
                <div key={idx} className="flex items-center gap-2">
                  <AlertCircle className="h-3.5 w-3.5 shrink-0" />
                  <span>{w}</span>
                </div>
              ))}
            </div>
          )}

          {showCsvMapper && payload.csv_headers && (
            <CsvColumnMapper
              headers={payload.csv_headers}
              onApply={(cfg, profileName) => handleReparse(undefined, cfg, profileName)}
            />
          )}

          {/* Split Pane: Left Original Preview | Right Editable Parsed Data */}
          <div className="grid gap-5 lg:grid-cols-12">
            {/* Left Preview Pane */}
            <div className="flex flex-col rounded-xl border border-slate-200 dark:border-slate-800 lg:col-span-5">
              <div className="flex items-center justify-between border-b border-slate-200 px-3 py-2 text-xs dark:border-slate-800">
                <span className="font-semibold">Original Document</span>
                <div className="flex gap-1">
                  <button
                    onClick={() => setPreviewMode('file')}
                    className={`rounded-md px-2 py-1 ${previewMode === 'file' ? 'bg-indigo-500/15 text-indigo-400' : 'text-slate-500'}`}
                  >
                    <Eye className="inline h-3.5 w-3.5" /> File
                  </button>
                  <button
                    onClick={() => setPreviewMode('text')}
                    className={`rounded-md px-2 py-1 ${previewMode === 'text' ? 'bg-indigo-500/15 text-indigo-400' : 'text-slate-500'}`}
                  >
                    <FileCode2 className="inline h-3.5 w-3.5" /> Extracted Text
                  </button>
                </div>
              </div>
              {previewMode === 'file' && selectedDoc.mime_type === 'application/pdf' ? (
                <iframe
                  title="PDF Preview"
                  src={`/api/v1/inbox/${selectedDoc.id}/file`}
                  className="h-[520px] w-full rounded-b-xl bg-slate-950"
                />
              ) : (
                <pre className="h-[520px] overflow-auto whitespace-pre-wrap p-3 font-mono text-[11px] leading-relaxed text-slate-600 dark:text-slate-300">
                  {selectedDoc.extracted_text || '(No extracted text available)'}
                </pre>
              )}
            </div>

            {/* Right Review & Edit Pane */}
            <div className="flex flex-col gap-4 lg:col-span-7">
              {(payload.document_kind === 'statement' ||
                payload.document_kind === 'balance_statement' ||
                payload.document_kind === 'unknown') && (
                <StagedTransactionsEditor
                  payload={payload}
                  accounts={accounts}
                  categories={categories}
                  selectedAccountId={selectedAccountId}
                  recordBalance={recordBalance}
                  creatingAccount={creatingAccount}
                  onSelectAccount={setSelectedAccountId}
                  onQuickCreateAccount={handleQuickCreateAccount}
                  onToggleRecordBalance={setRecordBalance}
                  onChangePayload={setPayload}
                  onClassifyRow={handleClassifyStagedRow}
                />
              )}

              {payload.document_kind === 'paystub' && payload.paystub && (
                <StagedPaystubEditor
                  paystub={payload.paystub}
                  accounts={accounts}
                  depositAccountId={depositAccountId}
                  createPaystubTx={createPaystubTx}
                  onChangePaystub={(next) => setPayload({ ...payload, paystub: next })}
                  onChangeDepositAccount={setDepositAccountId}
                  onToggleCreatePaystubTx={setCreatePaystubTx}
                />
              )}

              {payload.document_kind === 'mortgage' && payload.mortgage && (
                <StagedMortgageEditor
                  mortgage={payload.mortgage}
                  suggestedAccountName={payload.suggested_account_name}
                  accounts={accounts}
                  selectedAccountId={selectedAccountId}
                  recordBalance={recordBalance}
                  creatingAccount={creatingAccount}
                  onSelectAccount={setSelectedAccountId}
                  onQuickCreateAccount={handleQuickCreateAccount}
                  onToggleRecordBalance={setRecordBalance}
                  onChangeMortgage={(next, syncStatementDate, syncBalance) =>
                    setPayload({
                      ...payload,
                      statement_date: syncStatementDate ?? payload.statement_date,
                      ending_balance_cents:
                        syncBalance !== undefined ? syncBalance : payload.ending_balance_cents,
                      mortgage: next,
                    })
                  }
                />
              )}

              {payload.document_kind === 'w2' && payload.w2 && (
                <StagedW2Editor
                  w2={payload.w2}
                  onChange={(next) => setPayload({ ...payload, w2: next })}
                />
              )}

              {payload.document_kind === 'tax_return' && payload.tax_return && (
                <StagedTaxReturnEditor
                  taxReturn={payload.tax_return}
                  onChange={(next) => setPayload({ ...payload, tax_return: next })}
                />
              )}

              {payload.document_kind === 'bill' && payload.bill && (
                <StagedBillEditor
                  bill={payload.bill}
                  bills={bills}
                  onChange={(next) => setPayload({ ...payload, bill: next })}
                />
              )}

              {selectedDoc.status !== 'committed' && (
                <div className="mt-auto flex flex-wrap items-center justify-end gap-3 border-t border-slate-200 pt-4 dark:border-slate-800">
                  <button
                    onClick={() => void handleDiscard(selectedDoc.id)}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 px-4 py-2 text-xs font-semibold text-slate-500 hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
                  >
                    <XCircle className="h-4 w-4" />
                    Discard
                  </button>
                  <button
                    onClick={handleCommit}
                    disabled={committing}
                    className="inline-flex items-center gap-2 rounded-xl bg-emerald-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-emerald-500 disabled:opacity-60"
                  >
                    <CheckCircle2 className="h-4 w-4" />
                    {committing ? 'Committing...' : 'Approve & Commit to Ledger'}
                  </button>
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      <DocumentQueue
        docs={docs}
        filterStatus={filterStatus}
        selectedDocId={selectedDoc?.id ?? null}
        onChangeFilterStatus={setFilterStatus}
        onSelectDoc={(doc) => openDocument(doc)}
        onDeleteDoc={(id) => void handleDelete(id)}
      />
    </div>
  );
}
