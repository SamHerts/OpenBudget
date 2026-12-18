import { Download, Trash2 } from 'lucide-react';
import type { DocumentVaultItem, DocumentVaultQueryParams } from '../../lib/types';
import { SortableHeader, type SortDir } from '../inbox/SortableHeader';
import {
  formatBytes,
  kindBadgeClass,
  kindLabel,
  linkedRecordBadges,
  needsReview,
  parsePayload,
  statusBadgeClass,
  statusLabel,
  summarizePayload,
} from './documentMeta';

export type DocumentSortKey = NonNullable<DocumentVaultQueryParams['sort']>;

interface DocumentTableProps {
  items: DocumentVaultItem[];
  loading: boolean;
  emptyMessage: string;
  selectedId: string | null;
  sortKey: DocumentSortKey;
  sortDir: SortDir;
  onSort: (key: DocumentSortKey) => void;
  onSelect: (item: DocumentVaultItem) => void;
  onDelete: (item: DocumentVaultItem) => void;
}

function DetailsCell({ doc }: { doc: DocumentVaultItem }) {
  if (doc.status === 'error') {
    return (
      <span className="line-clamp-2 text-rose-500 dark:text-rose-400" title={doc.error_message ?? ''}>
        {doc.error_message || 'Could not be parsed'}
      </span>
    );
  }
  if (doc.status === 'staged') {
    const summary = summarizePayload(parsePayload(doc.staged_payload_json));
    return (
      <span className="font-mono-num text-[11px] text-slate-600 dark:text-slate-300">
        {summary ?? 'Parsed — ready to review'}
      </span>
    );
  }
  const badges = linkedRecordBadges(doc);
  if (badges.length === 0) return <span className="text-slate-400">—</span>;
  return (
    <div className="flex flex-wrap gap-1">
      {badges.map((b) => (
        <span
          key={b}
          className="rounded-md bg-slate-100 px-2 py-0.5 font-mono-num text-[10px] font-medium text-slate-600 dark:bg-slate-800 dark:text-slate-300"
        >
          {b}
        </span>
      ))}
    </div>
  );
}

export function DocumentTable({
  items,
  loading,
  emptyMessage,
  selectedId,
  sortKey,
  sortDir,
  onSort,
  onSelect,
  onDelete,
}: DocumentTableProps) {
  const header = (label: string, key: DocumentSortKey) => (
    <SortableHeader label={label} sortKey={key} activeKey={sortKey} dir={sortDir} onSort={onSort} />
  );

  return (
    <div className="overflow-x-auto">
      <table className="w-full text-left text-xs">
        <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
          <tr>
            {header('File', 'file')}
            {header('Type', 'type')}
            {header('Date', 'date')}
            <th className="px-4 py-3">Details</th>
            {header('Status', 'status')}
            <th className="px-4 py-3 text-right">
              <span className="sr-only">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
          {loading && items.length === 0 ? (
            <tr>
              <td colSpan={6} className="px-4 py-12 text-center text-slate-500">
                Loading documents…
              </td>
            </tr>
          ) : items.length === 0 ? (
            <tr>
              <td colSpan={6} className="px-4 py-12 text-center text-slate-500">
                {emptyMessage}
              </td>
            </tr>
          ) : (
            items.map((doc) => {
              const selected = selectedId === doc.id;
              const review = needsReview(doc.status);
              return (
                <tr
                  key={doc.id}
                  onClick={() => onSelect(doc)}
                  aria-selected={selected}
                  className={`cursor-pointer transition ${
                    selected
                      ? 'bg-indigo-500/10'
                      : 'hover:bg-slate-50 dark:hover:bg-slate-800/40'
                  }`}
                >
                  <td className="max-w-[22rem] px-4 py-3">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onSelect(doc);
                      }}
                      className="block max-w-full truncate text-left font-medium text-slate-900 hover:text-indigo-500 dark:text-slate-100 dark:hover:text-indigo-300"
                      title={doc.original_filename}
                    >
                      {doc.original_filename}
                    </button>
                    <div className="truncate text-[11px] text-slate-500">
                      {doc.account_name ? `${doc.account_name} • ` : ''}
                      {formatBytes(doc.file_size_bytes)}
                    </div>
                  </td>
                  <td className="whitespace-nowrap px-4 py-3">
                    <span
                      className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${kindBadgeClass(doc.document_kind)}`}
                    >
                      {kindLabel(doc.document_kind)}
                    </span>
                  </td>
                  <td className="whitespace-nowrap px-4 py-3 font-mono-num text-slate-500">
                    <div>{doc.statement_date ?? doc.created_at.slice(0, 10)}</div>
                    <div className="text-[10px] text-slate-500/80">
                      {doc.statement_date ? 'Statement' : 'Added'}
                    </div>
                  </td>
                  <td className="max-w-[18rem] px-4 py-3">
                    <DetailsCell doc={doc} />
                  </td>
                  <td className="whitespace-nowrap px-4 py-3">
                    <span
                      className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${statusBadgeClass(doc.status)}`}
                    >
                      {statusLabel(doc.status)}
                    </span>
                  </td>
                  <td className="whitespace-nowrap px-4 py-3 text-right">
                    <div className="inline-flex items-center gap-1" onClick={(e) => e.stopPropagation()}>
                      <button
                        type="button"
                        onClick={() => onSelect(doc)}
                        className={`rounded-lg px-2.5 py-1 font-semibold ${
                          review
                            ? 'bg-indigo-600 text-white hover:bg-indigo-500'
                            : 'bg-indigo-500/10 text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300'
                        }`}
                      >
                        {review ? 'Review' : 'View'}
                      </button>
                      <a
                        href={`/api/v1/inbox/${doc.id}/file?download=true`}
                        download={doc.original_filename}
                        title="Download original file"
                        aria-label={`Download ${doc.original_filename}`}
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                      >
                        <Download className="h-3.5 w-3.5" />
                      </a>
                      <button
                        type="button"
                        onClick={() => onDelete(doc)}
                        title="Delete permanently"
                        aria-label={`Delete ${doc.original_filename}`}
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
  );
}
