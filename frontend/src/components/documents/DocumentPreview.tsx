import { useEffect, useState } from 'react';
import { Check, Copy, Eye, FileCode2 } from 'lucide-react';
import { isPdf } from './documentMeta';

interface DocumentPreviewProps {
  documentId: string;
  filename: string;
  mimeType: string;
  /** `undefined` while the full record is still loading. */
  extractedText: string | null | undefined;
}

/** Original-file viewer: embedded PDF or the text the parser extracted. */
export function DocumentPreview({
  documentId,
  filename,
  mimeType,
  extractedText,
}: DocumentPreviewProps) {
  const pdf = isPdf(mimeType);
  const [mode, setMode] = useState<'file' | 'text'>(pdf ? 'file' : 'text');
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    setMode(pdf ? 'file' : 'text');
  }, [documentId, pdf]);

  const tabClass = (active: boolean) =>
    `inline-flex items-center gap-1 rounded-md px-2 py-1 transition ${
      active
        ? 'bg-indigo-500/15 text-indigo-500 dark:text-indigo-300'
        : 'text-slate-500 hover:text-slate-700 dark:hover:text-slate-300'
    }`;

  return (
    <div className="flex min-w-0 flex-col rounded-xl border border-slate-200 dark:border-slate-800">
      <div className="flex items-center justify-between gap-2 border-b border-slate-200 px-3 py-2 text-xs dark:border-slate-800">
        <span className="font-semibold">Original document</span>
        <div className="flex items-center gap-1">
          {pdf && (
            <button type="button" onClick={() => setMode('file')} className={tabClass(mode === 'file')}>
              <Eye className="h-3.5 w-3.5" />
              PDF
            </button>
          )}
          <button type="button" onClick={() => setMode('text')} className={tabClass(mode === 'text')}>
            <FileCode2 className="h-3.5 w-3.5" />
            Extracted text
          </button>
          {mode === 'text' && extractedText && (
            <button
              type="button"
              onClick={() => {
                void navigator.clipboard.writeText(extractedText);
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1500);
              }}
              title="Copy extracted text"
              aria-label="Copy extracted text"
              className="ml-1 rounded-md px-2 py-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              {copied ? (
                <Check className="h-3.5 w-3.5 text-emerald-400" />
              ) : (
                <Copy className="h-3.5 w-3.5" />
              )}
            </button>
          )}
        </div>
      </div>

      {mode === 'file' && pdf ? (
        <iframe
          title={`Preview of ${filename}`}
          src={`/api/v1/inbox/${documentId}/file`}
          className="h-[560px] w-full rounded-b-xl bg-slate-950"
        />
      ) : extractedText === undefined ? (
        <div className="flex h-[560px] items-center justify-center">
          <div className="h-6 w-6 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
        </div>
      ) : (
        <pre className="h-[560px] overflow-auto whitespace-pre-wrap p-3 font-mono text-[11px] leading-relaxed text-slate-600 dark:text-slate-300">
          {extractedText || '(No extracted text available for this file)'}
        </pre>
      )}
    </div>
  );
}
