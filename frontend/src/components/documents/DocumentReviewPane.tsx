import { useState } from 'react';
import { AlertCircle, CheckCircle2, ShieldCheck, Sparkles, XCircle } from 'lucide-react';
import { api } from '../../lib/api';
import { useAiStatus } from '../../lib/aiContext';
import { accountTypeLabel } from '../../lib/format';
import type {
  Account,
  BillStatusItem,
  Category,
  CommitResult,
  CsvMappingConfig,
  DocumentRecord,
  ParsedDocument,
} from '../../lib/types';
import { CsvColumnMapper } from '../inbox/CsvColumnMapper';
import { StagedTransactionsEditor } from '../inbox/StagedTransactionsEditor';
import { StagedPaystubEditor } from '../inbox/StagedPaystubEditor';
import { StagedMortgageEditor } from '../inbox/StagedMortgageEditor';
import { StagedBillEditor, StagedTaxReturnEditor, StagedW2Editor } from '../inbox/StagedTaxEditor';
import { parsePayload } from './documentMeta';

export type Notify = (tone: 'info' | 'error', text: string) => void;

interface DocumentReviewPaneProps {
  /** Remount (via `key`) whenever this record is replaced, so local edits reset. */
  doc: DocumentRecord;
  accounts: Account[];
  categories: Category[];
  bills: BillStatusItem[];
  onAccountsChanged: (accounts: Account[]) => void;
  onReparsed: (doc: DocumentRecord) => void;
  onCommitted: (result: CommitResult) => void;
  onDiscard: () => void;
  notify: Notify;
}

const PARSE_AS_OPTIONS: [string, string][] = [
  ['statement', 'Bank / card statement'],
  ['balance_statement', 'Balance snapshot'],
  ['mortgage', 'Mortgage statement'],
  ['paystub', 'Paystub'],
  ['bill', 'Monthly bill'],
  ['w2', 'W-2 (local only)'],
  ['tax_return', 'Form 1040 (local only)'],
];

const LOCAL_ONLY_KINDS = new Set(['w2', 'tax_return']);

/** Staging workspace: edit what the parser extracted, then commit it to the ledger. */
export function DocumentReviewPane({
  doc,
  accounts,
  categories,
  bills,
  onAccountsChanged,
  onReparsed,
  onCommitted,
  onDiscard,
  notify,
}: DocumentReviewPaneProps) {
  const { aiStatus } = useAiStatus();
  const [payload, setPayload] = useState<ParsedDocument | null>(() =>
    parsePayload(doc.staged_payload_json)
  );
  const [selectedAccountId, setSelectedAccountId] = useState(() =>
    doc.account_id && accounts.some((a) => a.id === doc.account_id) ? doc.account_id : ''
  );
  const [depositAccountId, setDepositAccountId] = useState(
    () =>
      accounts.find((a) => a.account_type === 'checking')?.id ??
      accounts.find((a) => a.account_type === 'savings')?.id ??
      ''
  );
  const [recordBalance, setRecordBalance] = useState(true);
  const [createPaystubTx, setCreatePaystubTx] = useState(false);
  const [showCsvMapper, setShowCsvMapper] = useState(false);
  const [busy, setBusy] = useState<null | 'commit' | 'reparse' | 'assist' | 'account'>(null);

  const kind = payload?.document_kind ?? doc.document_kind;
  const localOnly = LOCAL_ONLY_KINDS.has(kind);

  const reparse = async (
    forcedKind?: string,
    csvConfig?: CsvMappingConfig,
    saveProfileName?: string
  ) => {
    setBusy('reparse');
    try {
      const updated = await api.reparseDocument(doc.id, {
        forced_document_kind: forcedKind,
        account_id: selectedAccountId || null,
        save_profile_name: saveProfileName,
        csv_config: csvConfig,
      });
      notify('info', `Re-parsed using ${updated.parser_used}.`);
      onReparsed(updated);
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Re-parse failed');
    } finally {
      setBusy(null);
    }
  };

  const aiAssist = async () => {
    setBusy('assist');
    try {
      const updated = await api.assistParseDocument(doc.id);
      notify('info', 'AI Assist extracted fields into staging. Verify carefully before committing.');
      onReparsed(updated);
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'AI Assist failed');
    } finally {
      setBusy(null);
    }
  };

  const quickCreateAccount = async () => {
    if (!payload) return;
    setBusy('account');
    try {
      const created = await api.createAccount({
        name:
          payload.suggested_account_name ||
          (payload.detected_institution ? `${payload.detected_institution} Account` : 'New Account'),
        institution: payload.detected_institution ?? '',
        account_type: payload.suggested_account_type || 'checking',
        last_four: payload.detected_account_last_four ?? undefined,
        current_balance_cents: payload.ending_balance_cents ?? 0,
      });
      onAccountsChanged(await api.listAccounts());
      setSelectedAccountId(created.id);
      notify(
        'info',
        `Created & linked account "${created.name}" (${accountTypeLabel(created.account_type)}).`
      );
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Failed creating account');
    } finally {
      setBusy(null);
    }
  };

  const classifyRow = async (idx: number, description: string) => {
    const row = payload?.transactions[idx];
    if (!row || !description.trim()) return;
    try {
      const res = await api.classifyPurchase({
        description,
        merchant: row.merchant,
        amount_cents: row.amount_cents,
      });
      if (!res.category_id) return;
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
    } catch {
      // keep the existing category
    }
  };

  const commit = async () => {
    if (!payload) return;
    setBusy('commit');
    try {
      const isPaystub = payload.document_kind === 'paystub' || Boolean(payload.paystub);
      const res = await api.commitDocument(doc.id, {
        account_id: isPaystub ? depositAccountId || null : selectedAccountId || null,
        payload,
        record_balance_snapshot: recordBalance,
        deposit_account_id: depositAccountId || null,
        create_paystub_deposit_tx: createPaystubTx,
      });
      onCommitted(res);
    } catch (err) {
      notify('error', err instanceof Error ? err.message : 'Commit failed');
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="flex min-w-0 flex-col gap-4">
      {/* Parser controls */}
      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-slate-200 bg-slate-50/70 px-3 py-2 text-xs dark:border-slate-800 dark:bg-slate-950/50">
        <label className="flex items-center gap-2">
          <span className="font-semibold text-slate-500">Parse as</span>
          <select
            value={kind}
            disabled={busy !== null}
            onChange={(e) => void reparse(e.target.value)}
            className="rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900"
          >
            {!PARSE_AS_OPTIONS.some(([k]) => k === kind) && <option value={kind}>Unclassified</option>}
            {PARSE_AS_OPTIONS.map(([k, label]) => (
              <option key={k} value={k}>
                {label}
              </option>
            ))}
          </select>
        </label>
        {payload?.csv_headers && payload.csv_headers.length > 0 && (
          <button
            type="button"
            onClick={() => setShowCsvMapper((v) => !v)}
            className={`rounded-lg border px-2.5 py-1 font-medium transition ${
              showCsvMapper
                ? 'border-indigo-500/40 bg-indigo-500/10 text-indigo-500 dark:text-indigo-300'
                : 'border-slate-300 hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800'
            }`}
          >
            Map CSV columns
          </button>
        )}
        <div className="ml-auto flex items-center gap-2">
          {busy === 'reparse' && <span className="text-slate-500">Re-parsing…</span>}
          {localOnly ? (
            <span className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2 py-1 font-semibold text-emerald-500">
              <ShieldCheck className="h-3.5 w-3.5" />
              Local only — cloud AI blocked
            </span>
          ) : (
            aiStatus?.enabled && (
              <button
                type="button"
                onClick={() => void aiAssist()}
                disabled={busy !== null}
                className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-2.5 py-1 font-semibold text-indigo-500 hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
              >
                <Sparkles className="h-3.5 w-3.5" />
                {busy === 'assist' ? 'Running AI Assist…' : 'AI Assist'}
              </button>
            )
          )}
        </div>
      </div>

      {doc.status === 'error' && doc.error_message && (
        <div className="flex items-start gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-500 dark:text-rose-300">
          <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>
            <strong>Parsing failed:</strong> {doc.error_message} Pick a document type above to
            retry{aiStatus?.enabled && !localOnly ? ', or try AI Assist' : ''}.
          </span>
        </div>
      )}

      {payload && payload.warnings.length > 0 && (
        <div className="space-y-1 rounded-xl border border-amber-500/30 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-600 dark:text-amber-400">
          {payload.warnings.map((w, idx) => (
            <div key={idx} className="flex items-start gap-2">
              <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span>{w}</span>
            </div>
          ))}
        </div>
      )}

      {showCsvMapper && payload?.csv_headers && (
        <CsvColumnMapper
          headers={payload.csv_headers}
          onApply={(cfg, profileName) => reparse(undefined, cfg, profileName)}
        />
      )}

      {payload && (
        <>
          {(kind === 'statement' || kind === 'balance_statement' || kind === 'unknown') && (
            <StagedTransactionsEditor
              payload={payload}
              accounts={accounts}
              categories={categories}
              selectedAccountId={selectedAccountId}
              recordBalance={recordBalance}
              creatingAccount={busy === 'account'}
              onSelectAccount={setSelectedAccountId}
              onQuickCreateAccount={() => void quickCreateAccount()}
              onToggleRecordBalance={setRecordBalance}
              onChangePayload={setPayload}
              onClassifyRow={classifyRow}
            />
          )}

          {kind === 'paystub' && payload.paystub && (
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

          {kind === 'mortgage' && payload.mortgage && (
            <StagedMortgageEditor
              mortgage={payload.mortgage}
              suggestedAccountName={payload.suggested_account_name}
              accounts={accounts}
              selectedAccountId={selectedAccountId}
              recordBalance={recordBalance}
              creatingAccount={busy === 'account'}
              onSelectAccount={setSelectedAccountId}
              onQuickCreateAccount={() => void quickCreateAccount()}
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

          {kind === 'w2' && payload.w2 && (
            <StagedW2Editor w2={payload.w2} onChange={(next) => setPayload({ ...payload, w2: next })} />
          )}

          {kind === 'tax_return' && payload.tax_return && (
            <StagedTaxReturnEditor
              taxReturn={payload.tax_return}
              onChange={(next) => setPayload({ ...payload, tax_return: next })}
            />
          )}

          {kind === 'bill' && payload.bill && (
            <StagedBillEditor
              bill={payload.bill}
              bills={bills}
              onChange={(next) => setPayload({ ...payload, bill: next })}
            />
          )}
        </>
      )}

      <div className="mt-auto flex flex-wrap items-center justify-end gap-3 border-t border-slate-200 pt-4 dark:border-slate-800">
        <button
          type="button"
          onClick={onDiscard}
          disabled={busy !== null}
          title="Keep the file in the archive but don't import anything from it"
          className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 px-4 py-2 text-xs font-semibold text-slate-500 hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:hover:bg-slate-800"
        >
          <XCircle className="h-4 w-4" />
          Discard
        </button>
        <button
          type="button"
          onClick={() => void commit()}
          disabled={busy !== null || !payload}
          className="inline-flex items-center gap-2 rounded-xl bg-emerald-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-emerald-500 disabled:opacity-50"
        >
          <CheckCircle2 className="h-4 w-4" />
          {busy === 'commit' ? 'Committing…' : 'Approve & commit to ledger'}
        </button>
      </div>
    </div>
  );
}
