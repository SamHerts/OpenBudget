import { Trash2 } from 'lucide-react';
import { formatMoney } from '../../lib/format';
import type { DocumentRecord, ParsedDocument } from '../../lib/types';

interface DocumentQueueProps {
  docs: DocumentRecord[];
  filterStatus: string;
  selectedDocId: string | null;
  onChangeFilterStatus: (status: string) => void;
  onSelectDoc: (doc: DocumentRecord) => void;
  onDeleteDoc: (id: string) => void;
}

function summarizeDoc(doc: DocumentRecord): {
  parsedPreview: ParsedDocument | null;
  summaryText: string;
} {
  let parsedPreview: ParsedDocument | null = null;
  if (doc.staged_payload_json) {
    try {
      parsedPreview = JSON.parse(doc.staged_payload_json) as ParsedDocument;
    } catch {
      parsedPreview = null;
    }
  }
  const bits: string[] = [];
  if (parsedPreview?.mortgage) {
    bits.push(`UPB ${formatMoney(parsedPreview.mortgage.unpaid_principal_cents)}`);
    if (parsedPreview.mortgage.interest_rate_millipct > 0) {
      bits.push(`${(parsedPreview.mortgage.interest_rate_millipct / 1000).toFixed(3)}%`);
    }
    if (parsedPreview.mortgage.payment_due_cents > 0) {
      bits.push(`Pmt ${formatMoney(parsedPreview.mortgage.payment_due_cents)}`);
    }
  } else if (parsedPreview?.w2) {
    bits.push(
      `${parsedPreview.w2.tax_year} W-2 • Wages ${formatMoney(parsedPreview.w2.box1_wages_cents)}`
    );
  } else if (parsedPreview?.tax_return) {
    bits.push(
      `${parsedPreview.tax_return.tax_year} 1040 • AGI ${formatMoney(parsedPreview.tax_return.agi_cents)} • Tax ${formatMoney(parsedPreview.tax_return.total_tax_cents)}`
    );
  } else if (parsedPreview?.paystub) {
    bits.push(
      `Gross ${formatMoney(parsedPreview.paystub.gross_pay_cents)} → Net ${formatMoney(parsedPreview.paystub.net_pay_cents)}`
    );
  } else if (parsedPreview?.bill) {
    bits.push(`Due ${formatMoney(parsedPreview.bill.amount_due_cents)}`);
  } else {
    if (parsedPreview && parsedPreview.transactions.length > 0) {
      bits.push(`${parsedPreview.transactions.length} txns`);
    }
    if (
      parsedPreview?.ending_balance_cents !== null &&
      parsedPreview?.ending_balance_cents !== undefined
    ) {
      bits.push(`Bal ${formatMoney(parsedPreview.ending_balance_cents)}`);
    }
  }
  if (doc.statement_date) {
    bits.push(doc.statement_date);
  }
  return {
    parsedPreview,
    summaryText: bits.length > 0 ? bits.join(' • ') : 'Needs review',
  };
}

export function DocumentQueue({
  docs,
  filterStatus,
  selectedDocId,
  onChangeFilterStatus,
  onSelectDoc,
  onDeleteDoc,
}: DocumentQueueProps) {
  return (
    <div className="rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 px-5 py-3.5 dark:border-slate-800">
        <div className="flex gap-1.5">
          {(['staged', 'committed', 'error', 'all'] as const).map((st) => (
            <button
              key={st}
              onClick={() => onChangeFilterStatus(st)}
              className={`rounded-lg px-3 py-1.5 text-xs font-semibold capitalize transition ${
                filterStatus === st
                  ? 'bg-indigo-600 text-white'
                  : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
              }`}
            >
              {st}
            </button>
          ))}
        </div>
        <span className="text-xs text-slate-500">{docs.length} documents</span>
      </div>

      <div className="overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
            <tr>
              <th className="px-4 py-3">File</th>
              <th className="px-4 py-3">Type</th>
              <th className="px-4 py-3">Parsed Summary</th>
              <th className="px-4 py-3">Parser</th>
              <th className="px-4 py-3">Status</th>
              <th className="px-4 py-3 text-right">Actions</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
            {docs.length === 0 ? (
              <tr>
                <td colSpan={6} className="px-4 py-10 text-center text-slate-500">
                  No {filterStatus === 'all' ? '' : filterStatus} documents yet. Drop a statement,
                  bill, CSV, OFX, or paystub above!
                </td>
              </tr>
            ) : (
              docs.map((doc) => {
                const { parsedPreview, summaryText } = summarizeDoc(doc);
                return (
                  <tr
                    key={doc.id}
                    className={`transition hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
                      selectedDocId === doc.id ? 'bg-indigo-500/10' : ''
                    }`}
                  >
                    <td className="px-4 py-3 font-medium">
                      <button
                        onClick={() => onSelectDoc(doc)}
                        className="text-left text-indigo-500 hover:underline dark:text-indigo-400"
                      >
                        {doc.original_filename}
                      </button>
                      <div className="text-[11px] text-slate-500">
                        {parsedPreview?.suggested_account_name ||
                          parsedPreview?.detected_institution ||
                          doc.source}{' '}
                        • {(doc.file_size_bytes / 1024).toFixed(0)} KB
                      </div>
                    </td>
                    <td className="px-4 py-3 uppercase whitespace-nowrap">
                      {doc.document_kind.replace('_', ' ')}
                    </td>
                    <td className="px-4 py-3 font-mono-num text-[11px] text-slate-300">
                      {summaryText}
                    </td>
                    <td className="px-4 py-3 text-slate-500">{doc.parser_used}</td>
                    <td className="px-4 py-3">
                      <span
                        className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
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
                    <td className="px-4 py-3 text-right">
                      <div className="inline-flex items-center gap-2">
                        <button
                          onClick={() => onSelectDoc(doc)}
                          className="rounded-lg bg-indigo-500/10 px-2.5 py-1 font-semibold text-indigo-400 hover:bg-indigo-500/20"
                        >
                          {doc.status === 'staged' ? 'Review' : 'Inspect'}
                        </button>
                        <button
                          onClick={() => onDeleteDoc(doc.id)}
                          title="Delete permanently"
                          className="rounded-lg p-1 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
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
  );
}
