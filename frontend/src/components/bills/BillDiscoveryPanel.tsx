import { BadgePercent, Check, CheckCheck, RefreshCw, RotateCcw, Sparkles, X } from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type { Account, Category, DiscoveredBillCandidate } from '../../lib/types';
import { IntegerInput, MoneyInput } from '../MoneyInput';
import {
  buildCandidateDraft,
  frequencyMeta,
  normalizeFrequency,
  parseIsoParts,
  type CandidateDraft,
} from './types';

interface BillDiscoveryPanelProps {
  candidates: DiscoveredBillCandidate[];
  drafts: Record<string, CandidateDraft>;
  dismissedCount: number;
  scanning: boolean;
  busyKey: string | null;
  bulkApproving: boolean;
  scanNotice: string | null;
  categories: Category[];
  accounts: Account[];
  onUpdateDraft: (fp: string, patch: Partial<CandidateDraft>) => void;
  onApproveCandidate: (cand: DiscoveredBillCandidate) => void;
  onDismissCandidate: (cand: DiscoveredBillCandidate) => void;
  onApproveSelected: () => void;
  onResetDismissed: () => void;
  onRescan: () => void;
  onClose: () => void;
}

export function BillDiscoveryPanel({
  candidates,
  drafts,
  dismissedCount,
  scanning,
  busyKey,
  bulkApproving,
  scanNotice,
  categories,
  accounts,
  onUpdateDraft,
  onApproveCandidate,
  onDismissCandidate,
  onApproveSelected,
  onResetDismissed,
  onRescan,
  onClose,
}: BillDiscoveryPanelProps) {
  const selectedCount = candidates.filter((c) => drafts[c.fingerprint]?.selected).length;

  return (
    <div className="rounded-2xl border border-indigo-500/30 bg-indigo-950/15 p-5 dark:bg-slate-900/90">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <Sparkles className="h-4 w-4 text-indigo-400" />
            <h2 className="text-sm font-bold">
              Auto-Detected Recurring Bills ({candidates.length})
            </h2>
          </div>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            Detected locally from your transaction cadence, billing day, amount consistency, and
            matching card credits. Review or tweak any field and click <strong>Approve</strong>.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {dismissedCount > 0 && (
            <button
              type="button"
              onClick={onResetDismissed}
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11px] font-medium text-slate-400 hover:bg-slate-800 hover:text-slate-200"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              Restore {dismissedCount} dismissed
            </button>
          )}
          <button
            type="button"
            onClick={onRescan}
            disabled={scanning}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700 px-2.5 py-1.5 text-[11px] font-medium text-slate-300 hover:bg-slate-800 disabled:opacity-50"
          >
            <RefreshCw className={`h-3 w-3 ${scanning ? 'animate-spin' : ''}`} />
            Rescan
          </button>
          {candidates.length > 0 && (
            <button
              type="button"
              onClick={onApproveSelected}
              disabled={bulkApproving || selectedCount === 0}
              className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-40"
            >
              <CheckCheck className="h-3.5 w-3.5" />
              {bulkApproving ? 'Approving...' : `Approve Selected (${selectedCount})`}
            </button>
          )}
          <button
            type="button"
            onClick={onClose}
            title="Hide suggestions"
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {scanNotice && candidates.length === 0 && (
        <div className="mt-4 rounded-xl border border-slate-800 bg-slate-950/60 px-4 py-3 text-xs text-slate-400">
          {scanNotice}
        </div>
      )}

      {candidates.length > 0 && (
        <div className="mt-4 space-y-3">
          {candidates.map((cand) => {
            const d = drafts[cand.fingerprint] ?? buildCandidateDraft(cand);
            const confPct = Math.round(cand.confidence * 100);
            const isBusy = busyKey === cand.fingerprint;
            const candNet = Math.max(0, d.expected_amount_cents - Math.max(0, d.offset_cents));
            return (
              <div
                key={cand.fingerprint}
                className={`rounded-xl border p-3.5 transition ${
                  d.selected
                    ? 'border-indigo-500/40 bg-white dark:bg-slate-950/80'
                    : 'border-slate-200/80 bg-white/70 dark:border-slate-800 dark:bg-slate-950/40'
                }`}
              >
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="flex items-start gap-2.5">
                    <input
                      type="checkbox"
                      checked={d.selected}
                      onChange={(e) => onUpdateDraft(cand.fingerprint, { selected: e.target.checked })}
                      className="mt-1 h-4 w-4 rounded accent-indigo-500"
                    />
                    <div>
                      <div className="flex flex-wrap items-center gap-2">
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-bold ${
                            confPct >= 85
                              ? 'bg-emerald-500/15 text-emerald-400'
                              : 'bg-indigo-500/15 text-indigo-400'
                          }`}
                        >
                          {confPct}% match
                        </span>
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${frequencyMeta(d.frequency).badgeClass}`}
                        >
                          {frequencyMeta(d.frequency).label}
                        </span>
                        {d.offset_cents > 0 && (
                          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-400">
                            <BadgePercent className="h-3 w-3" />
                            Credit -{formatMoney(d.offset_cents)} → Net {formatMoney(candNet)}
                          </span>
                        )}
                        <span className="text-[11px] text-slate-400">{cand.reason}</span>
                      </div>
                      <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-[11px] text-slate-500">
                        <span>Recent:</span>
                        {cand.sample_transactions.map((st, idx) => (
                          <span
                            key={`${st.tx_date}-${idx}`}
                            className="rounded bg-slate-100 px-1.5 py-0.5 font-mono-num text-[10px] text-slate-600 dark:bg-slate-900 dark:text-slate-300"
                          >
                            {st.tx_date} • {formatMoney(st.amount_cents)}
                          </span>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => onApproveCandidate(cand)}
                      className="inline-flex items-center gap-1 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                    >
                      <Check className="h-3.5 w-3.5" />
                      Approve
                    </button>
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => onDismissCandidate(cand)}
                      title="Dismiss suggestion"
                      className="inline-flex items-center gap-1 rounded-lg border border-slate-300 px-2.5 py-1.5 text-xs text-slate-500 hover:border-rose-500/40 hover:text-rose-400 dark:border-slate-700 dark:text-slate-400"
                    >
                      <X className="h-3.5 w-3.5" />
                      Dismiss
                    </button>
                  </div>
                </div>

                {/* Editable fields before approving */}
                <div className="mt-3 grid gap-2.5 border-t border-slate-200/70 pt-3 dark:border-slate-800/80 sm:grid-cols-2 lg:grid-cols-7">
                  <div>
                    <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                      Bill Name
                    </label>
                    <input
                      type="text"
                      value={d.name}
                      onChange={(e) => onUpdateDraft(cand.fingerprint, { name: e.target.value })}
                      className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs font-medium dark:border-slate-700 dark:bg-slate-900"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                      Gross ($)
                    </label>
                    <MoneyInput
                      valueCents={d.expected_amount_cents}
                      onChangeCents={(cents) =>
                        onUpdateDraft(cand.fingerprint, { expected_amount_cents: cents })
                      }
                      className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[10px] font-medium uppercase text-emerald-500">
                      Card Credit ($)
                    </label>
                    <MoneyInput
                      valueCents={d.offset_cents}
                      onChangeCents={(cents) =>
                        onUpdateDraft(cand.fingerprint, { offset_cents: Math.max(0, cents) })
                      }
                      className="w-full rounded-lg border border-emerald-500/30 bg-white px-2 py-1 font-mono-num text-xs text-emerald-400 dark:bg-slate-900"
                    />
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    <div>
                      <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                        Freq
                      </label>
                      <select
                        value={d.frequency}
                        onChange={(e) => {
                          const nextFreq = normalizeFrequency(e.target.value);
                          onUpdateDraft(cand.fingerprint, {
                            frequency: nextFreq,
                            anchor_date:
                              nextFreq === 'monthly'
                                ? ''
                                : d.anchor_date || cand.next_expected_date || cand.last_paid_date,
                          });
                        }}
                        className="w-full rounded-lg border border-slate-300 bg-white px-1.5 py-1 text-xs dark:border-slate-700 dark:bg-slate-900"
                      >
                        <option value="monthly">Monthly</option>
                        <option value="quarterly">Quarterly</option>
                        <option value="semiannual">Semi-Annual</option>
                        <option value="annual">Annual</option>
                        <option value="biweekly">Biweekly</option>
                        <option value="weekly">Weekly</option>
                      </select>
                    </div>
                    {d.frequency === 'monthly' ? (
                      <div>
                        <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                          Due Day
                        </label>
                        <IntegerInput
                          value={d.due_day}
                          min={1}
                          max={31}
                          onChange={(due_day) => onUpdateDraft(cand.fingerprint, { due_day })}
                          className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                        />
                      </div>
                    ) : (
                      <div>
                        <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                          Next Due
                        </label>
                        <input
                          type="date"
                          value={d.anchor_date}
                          onChange={(e) => {
                            const parts = parseIsoParts(e.target.value);
                            onUpdateDraft(cand.fingerprint, {
                              anchor_date: e.target.value,
                              due_day: parts ? parts.d : d.due_day,
                            });
                          }}
                          className="w-full rounded-lg border border-slate-300 bg-white px-1.5 py-1 font-mono-num text-[11px] dark:border-slate-700 dark:bg-slate-900"
                        />
                      </div>
                    )}
                  </div>
                  <div>
                    <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                      Category
                    </label>
                    <select
                      value={d.category_id}
                      onChange={(e) =>
                        onUpdateDraft(cand.fingerprint, { category_id: e.target.value })
                      }
                      className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs dark:border-slate-700 dark:bg-slate-900"
                    >
                      <option value="">Uncategorized</option>
                      {categories.map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.name}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                      Account
                    </label>
                    <select
                      value={d.account_id}
                      onChange={(e) =>
                        onUpdateDraft(cand.fingerprint, { account_id: e.target.value })
                      }
                      className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1 text-xs dark:border-slate-700 dark:bg-slate-900"
                    >
                      <option value="">Any Account</option>
                      {accounts.map((a) => (
                        <option key={a.id} value={a.id}>
                          {a.name}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label className="mb-1 block text-[10px] font-medium uppercase text-slate-500">
                      Match Pattern
                    </label>
                    <input
                      type="text"
                      value={d.vendor_pattern}
                      onChange={(e) =>
                        onUpdateDraft(cand.fingerprint, { vendor_pattern: e.target.value })
                      }
                      className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1 font-mono text-[11px] dark:border-slate-700 dark:bg-slate-900"
                    />
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
