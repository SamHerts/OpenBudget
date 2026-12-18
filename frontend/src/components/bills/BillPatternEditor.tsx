import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertCircle,
  Check,
  ChevronDown,
  ChevronUp,
  FlaskConical,
  Loader2,
  Search,
  Sparkles,
  Wand2,
  X,
} from 'lucide-react';
import { api } from '../../lib/api';
import { formatMoney } from '../../lib/format';
import type {
  BillVendorMatchType,
  PreviewBillPatternResponse,
  TransactionExpanded,
} from '../../lib/types';

interface BillPatternEditorProps {
  open: boolean;
  billName: string;
  vendorPattern: string;
  vendorMatchType: BillVendorMatchType;
  accountId: string;
  accountName?: string;
  expectedAmountCents: number;
  onChangePattern: (pattern: string) => void;
  onChangeMatchType: (matchType: BillVendorMatchType) => void;
  onApplyGenerated: (pattern: string, matchType: BillVendorMatchType) => void;
  onValidationChange?: (invalid: boolean) => void;
}

const REGEX_HINT_RE = /\(\?i\)|\(\?:|\|\\|\||\\\+|\\\*|\\\?|\\\.|\.\*|\\d|\\w|\\s|\[[^\]]+\]/;

function testBillPatternLocally(
  matchType: BillVendorMatchType,
  pattern: string,
  sample: string
): { valid: boolean; matched: boolean; error?: string } {
  const pat = pattern.trim();
  if (!pat) return { valid: true, matched: false };

  if (matchType === 'regex') {
    let source = pat;
    let flags = 'i';
    if (source.startsWith('(?-i)')) {
      source = source.slice(5);
      flags = '';
    } else if (source.startsWith('(?i)')) {
      source = source.slice(4);
      flags = 'i';
    }
    try {
      const re = new RegExp(source, flags);
      return { valid: true, matched: sample.trim() ? re.test(sample.trim()) : false };
    } catch (err) {
      return {
        valid: false,
        matched: false,
        error: err instanceof Error ? err.message : 'Invalid regular expression',
      };
    }
  }

  if (!sample.trim()) return { valid: true, matched: false };
  const s = sample.trim().toLowerCase();
  const p = pat.toLowerCase();
  const matched =
    matchType === 'contains'
      ? s.includes(p)
      : matchType === 'starts_with'
        ? s.startsWith(p)
        : s === p;
  return { valid: true, matched };
}

export function BillPatternEditor({
  open,
  billName,
  vendorPattern,
  vendorMatchType,
  accountId,
  accountName,
  expectedAmountCents,
  onChangePattern,
  onChangeMatchType,
  onApplyGenerated,
  onValidationChange,
}: BillPatternEditorProps) {
  // Live ledger match preview
  const [preview, setPreview] = useState<PreviewBillPatternResponse | null>(null);
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [showMatches, setShowMatches] = useState(false);
  const previewSeqRef = useRef(0);

  // Optional custom-string tester (like RulesTab)
  const [showTester, setShowTester] = useState(false);
  const [sampleInput, setSampleInput] = useState('');

  // Auto-generate from specific transactions picker
  const [pickerOpen, setPickerOpen] = useState(false);
  const [txSearch, setTxSearch] = useState('');
  const [debouncedTxSearch, setDebouncedTxSearch] = useState('');
  const [nearAmount, setNearAmount] = useState(false);
  const [onlyThisAccount, setOnlyThisAccount] = useState(false);
  const [includeTransfers, setIncludeTransfers] = useState(false);
  const [pickerTxs, setPickerTxs] = useState<TransactionExpanded[]>([]);
  const [loadingPickerTxs, setLoadingPickerTxs] = useState(false);
  const [selectedMap, setSelectedMap] = useState<Record<string, TransactionExpanded>>({});
  const [generating, setGenerating] = useState(false);
  const [generateNote, setGenerateNote] = useState<string | null>(null);
  const [generateError, setGenerateError] = useState<string | null>(null);
  const [unmarkingId, setUnmarkingId] = useState<string | null>(null);
  const [previewNonce, setPreviewNonce] = useState(0);
  const pickerSeqRef = useRef(0);

  // Reset transient UI whenever modal opens/closes
  useEffect(() => {
    if (!open) {
      setPickerOpen(false);
      setTxSearch('');
      setDebouncedTxSearch('');
      setIncludeTransfers(false);
      setSelectedMap({});
      setGenerateNote(null);
      setGenerateError(null);
      setShowMatches(false);
      setShowTester(false);
      setSampleInput('');
      setPreview(null);
    }
  }, [open]);

  const effectivePattern = vendorPattern.trim() || (vendorMatchType === 'contains' ? billName.trim() : '');

  const localCheck = useMemo(
    () => testBillPatternLocally(vendorMatchType, vendorPattern, sampleInput),
    [vendorMatchType, vendorPattern, sampleInput]
  );

  const serverInvalid =
    vendorMatchType === 'regex' && preview !== null && !preview.valid && Boolean(vendorPattern.trim());
  const isInvalid = !localCheck.valid || serverInvalid;

  useEffect(() => {
    onValidationChange?.(isInvalid);
  }, [isInvalid, onValidationChange]);

  const looksLikeRegexInContains =
    vendorMatchType === 'contains' &&
    vendorPattern.trim().length >= 3 &&
    REGEX_HINT_RE.test(vendorPattern);

  // Debounced backend preview of actual matching ledger transactions
  useEffect(() => {
    if (!open) return;
    const pat = effectivePattern;
    if (!pat) {
      setPreview(null);
      setLoadingPreview(false);
      return;
    }
    if (!localCheck.valid) {
      setPreview({
        valid: false,
        error: localCheck.error ?? 'Invalid regular expression',
        matched_count: 0,
        distinct_merchants: [],
        matches: [],
        skipped_transfer_count: 0,
        skipped_transfers: [],
      });
      setLoadingPreview(false);
      return;
    }

    const seq = ++previewSeqRef.current;
    setLoadingPreview(true);
    const timer = window.setTimeout(() => {
      void api
        .previewBillPattern({
          vendor_pattern: pat,
          vendor_match_type: vendorMatchType,
          account_id: accountId || null,
          limit: 25,
        })
        .then((res) => {
          if (seq !== previewSeqRef.current) return;
          setPreview(res);
        })
        .catch(() => {
          if (seq !== previewSeqRef.current) return;
          setPreview(null);
        })
        .finally(() => {
          if (seq !== previewSeqRef.current) return;
          setLoadingPreview(false);
        });
    }, 240);

    return () => window.clearTimeout(timer);
  }, [
    open,
    effectivePattern,
    vendorMatchType,
    accountId,
    localCheck.valid,
    localCheck.error,
    previewNonce,
  ]);

  // Debounce picker search input
  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedTxSearch(txSearch.trim()), 200);
    return () => window.clearTimeout(timer);
  }, [txSearch]);

  // Load candidate expense transactions when picker is open
  useEffect(() => {
    if (!open || !pickerOpen) return;
    const seq = ++pickerSeqRef.current;
    setLoadingPickerTxs(true);

    const amtTolerance =
      nearAmount && expectedAmountCents > 0
        ? Math.max(100, Math.round(expectedAmountCents * 0.15))
        : null;

    void api
      .listTransactions({
        search: debouncedTxSearch || undefined,
        account_id: onlyThisAccount && accountId ? accountId : undefined,
        direction: 'expense',
        include_transfers: includeTransfers,
        include_excluded: false,
        min_amount_cents:
          amtTolerance !== null ? Math.max(1, expectedAmountCents - amtTolerance) : undefined,
        max_amount_cents: amtTolerance !== null ? expectedAmountCents + amtTolerance : undefined,
        sort_by: 'date_desc',
        limit: 80,
      })
      .then((res) => {
        if (seq !== pickerSeqRef.current) return;
        setPickerTxs(res.items);
      })
      .catch(() => {
        if (seq !== pickerSeqRef.current) return;
        setPickerTxs([]);
      })
      .finally(() => {
        if (seq !== pickerSeqRef.current) return;
        setLoadingPickerTxs(false);
      });
  }, [
    open,
    pickerOpen,
    debouncedTxSearch,
    nearAmount,
    onlyThisAccount,
    includeTransfers,
    accountId,
    expectedAmountCents,
    previewNonce,
  ]);

  const handleTogglePicker = () => {
    if (!pickerOpen) {
      // Smart default: when the bill already has an expected amount (e.g. $14.18),
      // default to filtering near that amount so differently-named charges for the same bill
      // (like "Walmart+ Member" and "WMT PLUS") immediately surface together.
      setNearAmount(expectedAmountCents > 0);
      setOnlyThisAccount(Boolean(accountId));
      setGenerateError(null);
    }
    setPickerOpen((prev) => !prev);
  };

  const selectedList = useMemo(() => Object.values(selectedMap), [selectedMap]);

  const toggleSelectTx = (tx: TransactionExpanded) => {
    setSelectedMap((prev) => {
      const next = { ...prev };
      if (next[tx.id]) {
        delete next[tx.id];
      } else {
        next[tx.id] = tx;
      }
      return next;
    });
    setGenerateError(null);
  };

  const handleUnmarkTransfer = async (txId: string) => {
    setUnmarkingId(txId);
    try {
      await api.updateTransaction(txId, { is_transfer: false });
      setPreviewNonce((n) => n + 1);
    } catch (err) {
      setGenerateError(err instanceof Error ? err.message : 'Failed updating transfer flag');
    } finally {
      setUnmarkingId(null);
    }
  };

  const handleGenerateRegex = async () => {
    const ids = Object.keys(selectedMap);
    if (ids.length === 0) return;
    setGenerating(true);
    setGenerateError(null);
    setGenerateNote(null);
    try {
      const res = await api.generateBillPattern({
        transaction_ids: ids,
        account_id: accountId || null,
      });
      onApplyGenerated(res.pattern, res.vendor_match_type);
      setPreview(res.preview);
      setShowMatches(true);
      setGenerateNote(
        `Generated ${res.branches.length > 1 ? `${res.branches.length}-branch ` : ''}regex from ${res.selected_count} selected transaction${res.selected_count === 1 ? '' : 's'} — matches ${res.preview.matched_count} transaction${res.preview.matched_count === 1 ? '' : 's'} in your ledger.`
      );
      setPickerOpen(false);
    } catch (err) {
      setGenerateError(err instanceof Error ? err.message : 'Failed to generate regex pattern');
    } finally {
      setGenerating(false);
    }
  };

  const placeholderByType: Record<BillVendorMatchType, string> = {
    contains: 'e.g. Peacock or Walmart+ Member',
    starts_with: 'e.g. Walmart+',
    exact: 'Exact merchant name',
    regex: '(?i)(?:Walmart\\+ Member|WMT Plus)',
  };

  const errorMessage =
    (!localCheck.valid && localCheck.error) || (serverInvalid && preview?.error) || null;

  return (
    <div className="space-y-3 rounded-xl border border-slate-200 bg-slate-50/70 p-3.5 dark:border-slate-800 dark:bg-slate-950/60">
      {/* Header: Match Type selector + Auto-generate button */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <label className="text-xs font-semibold text-slate-700 dark:text-slate-200">
          Merchant Match Pattern
        </label>
        <div className="flex flex-wrap items-center gap-2">
          <select
            aria-label="Merchant match type"
            value={vendorMatchType}
            onChange={(e) => onChangeMatchType(e.target.value as BillVendorMatchType)}
            className="rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-800 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
          >
            <option value="contains">Contains (case-insensitive)</option>
            <option value="starts_with">Starts With</option>
            <option value="exact">Exact Match</option>
            <option value="regex">Regex</option>
          </select>
          <button
            type="button"
            onClick={handleTogglePicker}
            className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-semibold transition ${
              pickerOpen
                ? 'border-indigo-500 bg-indigo-600 text-white'
                : 'border-indigo-500/40 bg-indigo-500/10 text-indigo-600 hover:bg-indigo-500/20 dark:text-indigo-300'
            }`}
          >
            <Wand2 className="h-3.5 w-3.5" />
            {pickerOpen ? 'Hide Transaction Picker' : 'Auto-generate from Transactions'}
          </button>
        </div>
      </div>

      {/* Editable Pattern Input (textarea for regex like RulesTab, input otherwise) */}
      <div>
        {vendorMatchType === 'regex' ? (
          <textarea
            rows={2}
            placeholder={placeholderByType.regex}
            value={vendorPattern}
            onChange={(e) => {
              setGenerateNote(null);
              onChangePattern(e.target.value);
            }}
            className={`w-full rounded-xl border bg-white px-3 py-2 font-mono text-xs text-slate-900 outline-none focus:border-indigo-500 dark:bg-slate-950 dark:text-slate-100 ${
              errorMessage
                ? 'border-rose-500/70 dark:border-rose-500/70'
                : 'border-slate-300 dark:border-slate-700'
            }`}
          />
        ) : (
          <input
            type="text"
            placeholder={placeholderByType[vendorMatchType]}
            value={vendorPattern}
            onChange={(e) => {
              setGenerateNote(null);
              onChangePattern(e.target.value);
            }}
            className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-xs text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        )}

        {errorMessage && (
          <p className="mt-1 flex items-center gap-1 text-[11px] text-rose-500 dark:text-rose-400">
            <AlertCircle className="h-3.5 w-3.5 shrink-0" />
            <span>{errorMessage}</span>
          </p>
        )}

        {looksLikeRegexInContains && (
          <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-700 dark:text-amber-300">
            <span>This looks like a regex pattern, but Match Type is set to Contains.</span>
            <button
              type="button"
              onClick={() => onChangeMatchType('regex')}
              className="rounded-md bg-amber-500/20 px-2 py-0.5 font-semibold hover:bg-amber-500/30"
            >
              Switch to Regex
            </button>
          </div>
        )}

        {generateNote && !errorMessage && (
          <p className="mt-1.5 flex items-center gap-1.5 text-[11px] text-emerald-600 dark:text-emerald-400">
            <Sparkles className="h-3.5 w-3.5 shrink-0" />
            <span>{generateNote}</span>
          </p>
        )}

        {vendorMatchType === 'regex' && !errorMessage && (
          <p className="mt-1 text-[10px] text-slate-500">
            Case-insensitive by default. Separate alternate merchant names with{' '}
            <code className="rounded bg-slate-200/80 px-1 dark:bg-slate-800">|</code> and escape
            literal <code className="rounded bg-slate-200/80 px-1 dark:bg-slate-800">+</code> or{' '}
            <code className="rounded bg-slate-200/80 px-1 dark:bg-slate-800">*</code> (e.g.{' '}
            <code className="rounded bg-slate-200/80 px-1 dark:bg-slate-800">
              Walmart\+ Member|WMT Plus
            </code>
            ).
          </p>
        )}
      </div>

      {/* Collapsible Transaction Picker for Auto-generating Regex */}
      {pickerOpen && (
        <div className="space-y-2.5 rounded-xl border border-indigo-500/30 bg-white p-3 dark:bg-slate-900/90">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <div className="text-xs font-semibold text-indigo-600 dark:text-indigo-300">
                Select Transactions to Auto-Generate Regex
              </div>
              <p className="text-[11px] text-slate-500">
                Check one or more examples (even across different merchant names) to build a clean
                regex covering all of them.
              </p>
            </div>
            <button
              type="button"
              onClick={() => setPickerOpen(false)}
              className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* Selected chips (persisted across searches) */}
          {selectedList.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5 rounded-lg border border-indigo-500/20 bg-indigo-500/5 px-2.5 py-2">
              <span className="text-[10px] font-semibold uppercase text-indigo-500 dark:text-indigo-300">
                Selected ({selectedList.length}):
              </span>
              {selectedList.map((tx) => (
                <button
                  key={tx.id}
                  type="button"
                  onClick={() => toggleSelectTx(tx)}
                  title={`${tx.tx_date} • ${tx.merchant} (${formatMoney(Math.abs(tx.amount_cents))}) — click to remove`}
                  className="inline-flex max-w-60 items-center gap-1 rounded-full bg-indigo-600/15 px-2 py-0.5 text-[11px] font-medium text-indigo-700 hover:bg-rose-500/15 hover:text-rose-600 dark:text-indigo-200 dark:hover:text-rose-300"
                >
                  <span className="truncate">{tx.merchant}</span>
                  <span className="shrink-0 font-mono-num text-[10px] opacity-75">
                    {formatMoney(Math.abs(tx.amount_cents))}
                  </span>
                  <X className="h-3 w-3 shrink-0" />
                </button>
              ))}
              <button
                type="button"
                onClick={() => setSelectedMap({})}
                className="ml-auto text-[10px] font-medium text-slate-500 underline hover:text-slate-700 dark:hover:text-slate-300"
              >
                Clear all
              </button>
            </div>
          )}

          {/* Picker search & quick filter pills */}
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative min-w-48 flex-1">
              <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-400" />
              <input
                type="text"
                placeholder="Search merchant or description (e.g. walmart, wmt)..."
                value={txSearch}
                onChange={(e) => setTxSearch(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 py-1.5 pl-8 pr-7 text-xs text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
              {txSearch && (
                <button
                  type="button"
                  onClick={() => setTxSearch('')}
                  className="absolute right-2 top-1.5 rounded p-0.5 text-slate-400 hover:text-slate-600"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>

            {expectedAmountCents > 0 && (
              <button
                type="button"
                onClick={() => setNearAmount((v) => !v)}
                className={`rounded-lg border px-2.5 py-1.5 text-[11px] font-medium transition ${
                  nearAmount
                    ? 'border-indigo-500/50 bg-indigo-500/15 text-indigo-600 dark:text-indigo-300'
                    : 'border-slate-300 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-400 dark:hover:bg-slate-800'
                }`}
              >
                Near {formatMoney(expectedAmountCents)} (±15%)
              </button>
            )}

            {accountId && (
              <button
                type="button"
                onClick={() => setOnlyThisAccount((v) => !v)}
                className={`rounded-lg border px-2.5 py-1.5 text-[11px] font-medium transition ${
                  onlyThisAccount
                    ? 'border-sky-500/50 bg-sky-500/15 text-sky-600 dark:text-sky-300'
                    : 'border-slate-300 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-400 dark:hover:bg-slate-800'
                }`}
              >
                {accountName ? `Account: ${accountName}` : 'Selected account only'}
              </button>
            )}

            <button
              type="button"
              onClick={() => setIncludeTransfers((v) => !v)}
              title="Include transactions currently marked as transfers"
              className={`rounded-lg border px-2.5 py-1.5 text-[11px] font-medium transition ${
                includeTransfers
                  ? 'border-amber-500/50 bg-amber-500/15 text-amber-600 dark:text-amber-300'
                  : 'border-slate-300 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-400 dark:hover:bg-slate-800'
              }`}
            >
              Include transfers
            </button>
          </div>

          {/* Candidate transaction list */}
          <div className="max-h-52 overflow-y-auto rounded-lg border border-slate-200 dark:border-slate-800">
            {loadingPickerTxs ? (
              <div className="flex items-center justify-center gap-2 py-6 text-xs text-slate-500">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                Loading transactions...
              </div>
            ) : pickerTxs.length === 0 ? (
              <div className="space-y-2 py-6 text-center text-xs text-slate-500">
                <div>No expense transactions match the current picker filters.</div>
                <div className="flex flex-wrap justify-center gap-2">
                  {(nearAmount || onlyThisAccount || txSearch) && (
                    <button
                      type="button"
                      onClick={() => {
                        setNearAmount(false);
                        setOnlyThisAccount(false);
                        setTxSearch('');
                      }}
                      className="rounded-lg bg-slate-200 px-2.5 py-1 text-[11px] font-semibold text-slate-700 hover:bg-slate-300 dark:bg-slate-800 dark:text-slate-200"
                    >
                      Show all recent expenses
                    </button>
                  )}
                  {!includeTransfers && (
                    <button
                      type="button"
                      onClick={() => setIncludeTransfers(true)}
                      className="rounded-lg border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-semibold text-amber-600 hover:bg-amber-500/20 dark:text-amber-300"
                    >
                      Also check transfers
                    </button>
                  )}
                </div>
              </div>
            ) : (
              <div className="divide-y divide-slate-200/70 dark:divide-slate-800">
                {pickerTxs.map((tx) => {
                  const checked = Boolean(selectedMap[tx.id]);
                  return (
                    <label
                      key={tx.id}
                      className={`flex cursor-pointer items-center gap-2.5 px-3 py-2 text-xs transition hover:bg-slate-50 dark:hover:bg-slate-800/60 ${
                        checked ? 'bg-indigo-500/10' : ''
                      }`}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleSelectTx(tx)}
                        className="h-3.5 w-3.5 shrink-0 accent-indigo-600"
                      />
                      <span className="w-20 shrink-0 font-mono-num text-[11px] text-slate-500">
                        {tx.tx_date}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="truncate font-medium text-slate-800 dark:text-slate-100">
                            {tx.merchant}
                          </span>
                          {tx.is_transfer === 1 && (
                            <span className="shrink-0 rounded bg-amber-500/15 px-1.5 py-0.5 text-[9px] font-semibold uppercase text-amber-600 dark:text-amber-300">
                              Transfer
                            </span>
                          )}
                        </div>
                        <div className="truncate text-[10px] text-slate-500">
                          {tx.account_name}
                          {tx.raw_description &&
                            tx.raw_description.toLowerCase() !== tx.merchant.toLowerCase() && (
                              <> • {tx.raw_description}</>
                            )}
                        </div>
                      </div>
                      <span className="shrink-0 font-mono-num font-semibold text-slate-700 dark:text-slate-200">
                        {formatMoney(Math.abs(tx.amount_cents))}
                      </span>
                    </label>
                  );
                })}
              </div>
            )}
          </div>

          {generateError && (
            <div className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-500 dark:text-rose-400">
              {generateError}
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
            <span className="text-[11px] text-slate-500">
              Tip: Select one transaction from each naming variant (e.g.{' '}
              <span className="font-mono">Walmart+ Member</span> and{' '}
              <span className="font-mono">WMT PLUS</span>).
            </span>
            <button
              type="button"
              disabled={selectedList.length === 0 || generating}
              onClick={() => void handleGenerateRegex()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-45"
            >
              {generating ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Sparkles className="h-3.5 w-3.5" />
              )}
              {generating
                ? 'Generating...'
                : `Generate Regex (${selectedList.length} selected)`}
            </button>
          </div>
        </div>
      )}

      {/* Live Ledger Match Summary + Custom String Tester */}
      {effectivePattern && !errorMessage && (
        <div className="space-y-2 border-t border-slate-200/80 pt-2.5 dark:border-slate-800/80">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
            <div className="flex flex-wrap items-center gap-2">
              {loadingPreview ? (
                <span className="inline-flex items-center gap-1 text-slate-500">
                  <Loader2 className="h-3 w-3 animate-spin" />
                  Checking matches...
                </span>
              ) : preview && preview.valid ? (
                <button
                  type="button"
                  onClick={() => setShowMatches((v) => !v)}
                  className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 font-semibold transition ${
                    preview.matched_count > 0
                      ? 'bg-emerald-500/15 text-emerald-600 hover:bg-emerald-500/25 dark:text-emerald-400'
                      : 'bg-amber-500/15 text-amber-600 hover:bg-amber-500/25 dark:text-amber-400'
                  }`}
                >
                  {preview.matched_count > 0 ? (
                    <Check className="h-3 w-3" />
                  ) : (
                    <AlertCircle className="h-3 w-3" />
                  )}
                  Matches {preview.matched_count} expense transaction
                  {preview.matched_count === 1 ? '' : 's'}
                  {accountName ? ` in ${accountName}` : ''}
                  {preview.matched_count > 0 &&
                    (showMatches ? (
                      <ChevronUp className="h-3 w-3" />
                    ) : (
                      <ChevronDown className="h-3 w-3" />
                    ))}
                </button>
              ) : null}
            </div>

            <button
              type="button"
              onClick={() => setShowTester((v) => !v)}
              className="inline-flex items-center gap-1 rounded-lg px-2 py-0.5 text-[11px] font-medium text-slate-500 hover:bg-slate-200/70 hover:text-slate-700 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              <FlaskConical className="h-3 w-3" />
              {showTester ? 'Hide sample tester' : 'Test sample text'}
            </button>
          </div>

          {preview && preview.valid && preview.skipped_transfer_count > 0 && (
            <div className="space-y-1.5 rounded-lg border border-amber-500/35 bg-amber-500/10 p-2.5 text-[11px] text-amber-800 dark:text-amber-200">
              <div className="flex items-start gap-1.5 font-medium">
                <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-500" />
                <span>
                  {preview.skipped_transfer_count} matching transaction
                  {preview.skipped_transfer_count === 1 ? ' is' : 's are'} marked as a{' '}
                  <strong>Transfer</strong>, so recurring bills ignore{' '}
                  {preview.skipped_transfer_count === 1 ? 'it' : 'them'}. Unmark if it&rsquo;s a
                  real fee or bill:
                </span>
              </div>
              <div className="space-y-1">
                {preview.skipped_transfers.map((st) => (
                  <div
                    key={st.id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-white/80 px-2 py-1 text-[11px] dark:bg-slate-900/80"
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      <span className="font-mono-num text-[10px] text-slate-500">{st.tx_date}</span>
                      <span className="truncate font-medium text-slate-800 dark:text-slate-100">
                        {st.merchant}
                      </span>
                      <span className="shrink-0 font-mono-num font-semibold text-slate-700 dark:text-slate-200">
                        {formatMoney(Math.abs(st.amount_cents))}
                      </span>
                    </div>
                    <button
                      type="button"
                      disabled={unmarkingId === st.id}
                      onClick={() => void handleUnmarkTransfer(st.id)}
                      className="shrink-0 rounded-md bg-amber-600 px-2 py-0.5 text-[10px] font-semibold text-white hover:bg-amber-500 disabled:opacity-50"
                    >
                      {unmarkingId === st.id ? 'Updating...' : 'Unmark Transfer'}
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}

          {showMatches && preview && preview.valid && preview.matches.length > 0 && (
            <div className="max-h-36 overflow-y-auto rounded-lg border border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900/70">
              <div className="divide-y divide-slate-200/70 dark:divide-slate-800">
                {preview.matches.map((m) => (
                  <div
                    key={m.id}
                    className="flex items-center justify-between gap-2 px-2.5 py-1.5 text-[11px]"
                  >
                    <span className="w-20 shrink-0 font-mono-num text-[10px] text-slate-500">
                      {m.tx_date}
                    </span>
                    <span className="min-w-0 flex-1 truncate font-medium text-slate-700 dark:text-slate-200">
                      {m.merchant}
                    </span>
                    <span className="shrink-0 text-[10px] text-slate-500">{m.account_name}</span>
                    <span className="shrink-0 font-mono-num font-semibold text-slate-800 dark:text-slate-100">
                      {formatMoney(Math.abs(m.amount_cents))}
                    </span>
                  </div>
                ))}
              </div>
              {preview.matched_count > preview.matches.length && (
                <div className="border-t border-slate-200 px-2.5 py-1 text-center text-[10px] text-slate-500 dark:border-slate-800">
                  Showing {preview.matches.length} most recent of {preview.matched_count} matches
                </div>
              )}
            </div>
          )}

          {showTester && (
            <div className="rounded-lg border border-slate-200 bg-white p-2.5 dark:border-slate-800 dark:bg-slate-900/80">
              <div className="mb-1 flex items-center justify-between gap-2">
                <label className="text-[10px] font-medium text-slate-500">
                  Test pattern against a sample merchant / description
                </label>
                {sampleInput.trim() && localCheck.valid && (
                  <span
                    className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                      localCheck.matched
                        ? 'bg-emerald-500/15 text-emerald-500 dark:text-emerald-400'
                        : 'bg-amber-500/15 text-amber-500 dark:text-amber-400'
                    }`}
                  >
                    {localCheck.matched ? (
                      <>
                        <Check className="h-3 w-3" /> Matches!
                      </>
                    ) : (
                      <>
                        <X className="h-3 w-3" /> No match
                      </>
                    )}
                  </span>
                )}
              </div>
              <input
                type="text"
                placeholder="e.g. WMT PLUS Dec 2025 02737 8009666546 AR"
                value={sampleInput}
                onChange={(e) => setSampleInput(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-1.5 font-mono text-xs text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
}
