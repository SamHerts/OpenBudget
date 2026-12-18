import { useEffect, useState } from 'react';
import { AlertTriangle, Trash2 } from 'lucide-react';
import { Modal } from '../Modal';
import type { DocumentVaultItem } from '../../lib/types';
import { linkedRecordParts, totalLinkedCount } from './documentMeta';

interface DeleteDocumentModalProps {
  target: DocumentVaultItem | null;
  deleting: boolean;
  onCancel: () => void;
  onConfirm: (deleteLinkedRecords: boolean) => void;
}

export function DeleteDocumentModal({
  target,
  deleting,
  onCancel,
  onConfirm,
}: DeleteDocumentModalProps) {
  const [deleteLinked, setDeleteLinked] = useState(false);
  useEffect(() => setDeleteLinked(false), [target?.id]);

  const linkedTotal = target ? totalLinkedCount(target) : 0;
  const parts = target ? linkedRecordParts(target) : [];

  return (
    <Modal
      open={!!target}
      onClose={() => {
        if (!deleting) onCancel();
      }}
      title="Delete document"
      subtitle={target?.original_filename}
    >
      {target && (
        <div className="space-y-4 text-xs">
          <p className="text-slate-600 dark:text-slate-300">
            This permanently removes the file from disk and clears its duplicate hash so it can be
            uploaded again later.
          </p>

          {linkedTotal > 0 ? (
            <div className="space-y-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-950/70">
              <div>
                <div className="text-[11px] font-semibold uppercase tracking-wide text-slate-500">
                  Linked ledger records ({linkedTotal})
                </div>
                <div className="mt-2 flex flex-wrap gap-1.5">
                  {parts.map((label) => (
                    <span
                      key={label}
                      className="rounded-md bg-white px-2 py-0.5 font-mono-num text-[11px] font-medium text-slate-700 ring-1 ring-slate-200 dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700"
                    >
                      {label}
                    </span>
                  ))}
                </div>
              </div>

              <label className="flex cursor-pointer items-start gap-2.5 rounded-lg border border-slate-200 bg-white p-2.5 transition hover:border-rose-500/40 dark:border-slate-800 dark:bg-slate-900/80">
                <input
                  type="checkbox"
                  checked={deleteLinked}
                  onChange={(e) => setDeleteLinked(e.target.checked)}
                  className="mt-0.5 h-4 w-4 shrink-0 accent-rose-600"
                />
                <div>
                  <div className="font-semibold text-slate-900 dark:text-slate-100">
                    Also permanently delete all {linkedTotal} linked record
                    {linkedTotal === 1 ? '' : 's'}
                  </div>
                  <p className="mt-0.5 text-[11px] text-slate-500">
                    Removes every transaction, balance snapshot, paystub, statement, or tax form
                    imported from this file.
                  </p>
                </div>
              </label>

              {deleteLinked ? (
                <div className="flex items-start gap-2 rounded-lg border border-rose-500/35 bg-rose-500/10 p-2.5 text-[11px] text-rose-600 dark:text-rose-300">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-500" />
                  <span>
                    <strong>Permanent deletion:</strong> the file and{' '}
                    <strong>{parts.join(', ')}</strong> will be removed. This cannot be undone.
                  </span>
                </div>
              ) : (
                <div className="rounded-lg border border-amber-500/30 bg-amber-500/10 p-2.5 text-[11px] text-amber-700 dark:text-amber-300">
                  Only the file will be removed. Linked transactions stay in your ledger and will be
                  flagged as <strong>No doc</strong>.
                </div>
              )}
            </div>
          ) : (
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 text-[11px] text-slate-500 dark:border-slate-800 dark:bg-slate-950/70">
              No ledger records are linked to this file.
            </div>
          )}

          <div className="flex justify-end gap-2 pt-1">
            <button
              type="button"
              disabled={deleting}
              onClick={onCancel}
              className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 disabled:opacity-50 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={deleting}
              onClick={() => onConfirm(deleteLinked && linkedTotal > 0)}
              className="inline-flex items-center gap-1.5 rounded-xl bg-rose-600 px-4 py-2 text-xs font-semibold text-white hover:bg-rose-500 disabled:opacity-50"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {deleting
                ? 'Deleting…'
                : deleteLinked && linkedTotal > 0
                  ? `Delete file & ${linkedTotal} record${linkedTotal === 1 ? '' : 's'}`
                  : linkedTotal > 0
                    ? 'Delete file only'
                    : 'Delete file'}
            </button>
          </div>
        </div>
      )}
    </Modal>
  );
}
