import { forwardRef, type ReactNode } from 'react';
import { ChevronLeft, ChevronRight, Download, ExternalLink, FileText, Trash2, X } from 'lucide-react';
import type { DocumentRecord, DocumentVaultItem } from '../../lib/types';
import { DocumentPreview } from './DocumentPreview';
import {
  formatBytes,
  kindBadgeClass,
  kindLabel,
  needsReview,
  statusBadgeClass,
  statusLabel,
} from './documentMeta';

interface DocumentDetailPanelProps {
  item: DocumentVaultItem;
  /** Full record (with extracted text and staged payload); null while loading. */
  detail: DocumentRecord | null;
  position: { index: number; total: number } | null;
  onPrev: () => void;
  onNext: () => void;
  onClose: () => void;
  onDelete: () => void;
  /** Right-hand side: the review workspace or the records/metadata pane. */
  children: ReactNode;
}

const iconButton =
  'inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-2.5 py-1.5 text-xs font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800';

export const DocumentDetailPanel = forwardRef<HTMLDivElement, DocumentDetailPanelProps>(
  function DocumentDetailPanel(
    { item, detail, position, onPrev, onNext, onClose, onDelete, children },
    ref
  ) {
    const reviewing = needsReview(item.status);
    const meta = [
      item.account_name,
      item.statement_date ? `Statement ${item.statement_date}` : null,
      formatBytes(item.file_size_bytes),
      `Parser: ${detail?.parser_used ?? item.parser_used}`,
    ].filter(Boolean);

    return (
      <div
        ref={ref}
        data-ai-target={`document-${item.id}`}
        className={`scroll-mt-4 rounded-2xl border bg-white p-5 shadow-xl dark:bg-slate-900 ${
          reviewing ? 'border-indigo-500/50' : 'border-slate-200 dark:border-slate-800'
        }`}
      >
        <div className="mb-4 flex flex-wrap items-start justify-between gap-3 border-b border-slate-200 pb-4 dark:border-slate-800">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <FileText className="h-5 w-5 shrink-0 text-indigo-400" />
              <h2 className="truncate text-base font-bold" title={item.original_filename}>
                {item.original_filename}
              </h2>
              <span
                className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${kindBadgeClass(item.document_kind)}`}
              >
                {kindLabel(item.document_kind)}
              </span>
              <span
                className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${statusBadgeClass(item.status)}`}
              >
                {statusLabel(item.status)}
              </span>
            </div>
            <p className="mt-1 text-xs text-slate-500">{meta.join(' • ')}</p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {position && position.total > 1 && (
              <div className="flex items-center gap-1 rounded-lg border border-slate-300 bg-slate-50 px-1 py-0.5 text-[11px] font-medium dark:border-slate-700 dark:bg-slate-950">
                <button
                  type="button"
                  onClick={onPrev}
                  title="Previous document"
                  aria-label="Previous document"
                  className="rounded p-1 hover:bg-slate-200 dark:hover:bg-slate-800"
                >
                  <ChevronLeft className="h-3.5 w-3.5" />
                </button>
                <span className="px-1 font-mono-num">
                  {position.index + 1} / {position.total}
                </span>
                <button
                  type="button"
                  onClick={onNext}
                  title="Next document"
                  aria-label="Next document"
                  className="rounded p-1 hover:bg-slate-200 dark:hover:bg-slate-800"
                >
                  <ChevronRight className="h-3.5 w-3.5" />
                </button>
              </div>
            )}
            <a
              href={`/api/v1/inbox/${item.id}/file?download=true`}
              download={item.original_filename}
              className={iconButton}
              title="Download original file"
            >
              <Download className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">Download</span>
            </a>
            <a
              href={`/api/v1/inbox/${item.id}/file`}
              target="_blank"
              rel="noreferrer"
              className={iconButton}
              title="Open in a new tab"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">Open</span>
            </a>
            <button
              type="button"
              onClick={onDelete}
              title="Delete permanently"
              aria-label="Delete document"
              className="rounded-lg border border-rose-500/30 p-1.5 text-rose-400 hover:bg-rose-500/10"
            >
              <Trash2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={onClose}
              title="Close"
              aria-label="Close document"
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="grid gap-5 lg:grid-cols-12">
          <div className={`min-w-0 ${reviewing ? 'lg:col-span-5' : 'lg:col-span-8'}`}>
            <DocumentPreview
              documentId={item.id}
              filename={item.original_filename}
              mimeType={item.mime_type}
              extractedText={detail ? detail.extracted_text : undefined}
            />
          </div>
          <div className={`min-w-0 ${reviewing ? 'lg:col-span-7' : 'lg:col-span-4'}`}>
            {children}
          </div>
        </div>
      </div>
    );
  }
);
