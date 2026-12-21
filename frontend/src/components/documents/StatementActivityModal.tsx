import { useEffect, useMemo, useState } from 'react';
import { AlertTriangle, ListPlus } from 'lucide-react';
import { Modal } from '../Modal';
import { api } from '../../lib/api';
import { formatMoney } from '../../lib/format';
import type { ActivityImportReport } from '../../lib/types';

interface StatementActivityModalProps {
  open: boolean;
  onClose: () => void;
  /** Called after an import with the server's report. */
  onImported: (report: ActivityImportReport) => void;
}

/**
 * Previews, then imports, the activity rows (transfers, deposits, interest) that the current
 * parsers find in statements committed earlier as balances only.
 */
export function StatementActivityModal({ open, onClose, onImported }: StatementActivityModalProps) {
  const [preview, setPreview] = useState<ActivityImportReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setPreview(null);
    setError(null);
    setLoading(true);
    api
      .previewStatementActivity()
      .then((r) => {
        if (!cancelled) setPreview(r);
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Failed to scan statements');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open]);

  const totalNew = useMemo(
    () => preview?.documents.reduce((sum, d) => sum + d.new, 0) ?? 0,
    [preview],
  );
  const warned = preview?.documents.filter((d) => d.warnings.length > 0 || d.error) ?? [];

  const handleImport = async () => {
    setImporting(true);
    setError(null);
    try {
      const report = await api.importStatementActivity();
      onImported(report);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Import failed');
    } finally {
      setImporting(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={() => {
        if (!importing) onClose();
      }}
      title="Import statement activity"
      subtitle="Transfers, deposits and interest from statements imported as balances only"
      maxWidth="max-w-3xl"
    >
      <div className="space-y-4 text-xs">
        <p className="text-slate-600 dark:text-slate-300">
          Ally, M1 brokerage and Apex IRA statements list the money that moved in and out of the
          account. This adds those rows to committed statements that have no transactions yet and
          links them to the matching payment in your other accounts. Balances, snapshots and
          holdings are not changed.
        </p>

        {loading && <div className="py-6 text-center text-slate-500">Scanning statements…</div>}
        {error && (
          <div
            role="alert"
            className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-rose-500"
          >
            {error}
          </div>
        )}

        {preview && preview.documents.length === 0 && (
          <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 text-slate-500 dark:border-slate-800 dark:bg-slate-950/70">
            Checked {preview.documents_scanned} committed statement
            {preview.documents_scanned === 1 ? '' : 's'}: nothing to add.
          </div>
        )}

        {preview && preview.documents.length > 0 && (
          <div className="max-h-[50vh] overflow-auto rounded-xl border border-slate-200 dark:border-slate-800">
            <table className="w-full text-left">
              <thead className="sticky top-0 bg-slate-50 text-[11px] uppercase tracking-wide text-slate-500 dark:bg-slate-900">
                <tr>
                  <th className="px-3 py-2 font-semibold">Statement</th>
                  <th className="px-3 py-2 font-semibold">Account</th>
                  <th className="px-3 py-2 text-right font-semibold">New rows</th>
                  <th className="px-3 py-2 text-right font-semibold">Net</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {preview.documents.map((d) => (
                  <tr key={d.document_id} className="align-top">
                    <td className="px-3 py-2">
                      <div className="font-medium text-slate-800 dark:text-slate-100">
                        {d.filename}
                      </div>
                      {d.error && <div className="mt-0.5 text-rose-500">{d.error}</div>}
                      {d.warnings.map((w) => (
                        <div
                          key={w}
                          className="mt-0.5 flex items-start gap-1 text-amber-600 dark:text-amber-400"
                        >
                          <AlertTriangle className="mt-0.5 h-3 w-3 shrink-0" />
                          {w}
                        </div>
                      ))}
                    </td>
                    <td className="px-3 py-2 text-slate-600 dark:text-slate-300">
                      {d.account_name}
                    </td>
                    <td className="px-3 py-2 text-right font-mono-num">
                      {d.new}
                      {d.found > d.new && <span className="text-slate-400"> of {d.found}</span>}
                    </td>
                    <td className="px-3 py-2 text-right font-mono-num">
                      {d.new > 0 ? formatMoney(d.new_amount_cents, { showSign: true }) : '—'}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {warned.length > 0 && (
          <p className="text-[11px] text-amber-600 dark:text-amber-400">
            {warned.length} statement{warned.length === 1 ? ' has' : 's have'} a warning: check
            those rows against the PDF after importing.
          </p>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            disabled={importing}
            onClick={onClose}
            className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 disabled:opacity-50 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          >
            {totalNew > 0 ? 'Cancel' : 'Close'}
          </button>
          {totalNew > 0 && (
            <button
              type="button"
              disabled={importing}
              onClick={() => void handleImport()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              <ListPlus className="h-3.5 w-3.5" />
              {importing
                ? 'Importing…'
                : `Import ${totalNew} transaction${totalNew === 1 ? '' : 's'}`}
            </button>
          )}
        </div>
      </div>
    </Modal>
  );
}
