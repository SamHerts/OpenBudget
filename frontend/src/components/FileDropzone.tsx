import { useRef, useState } from 'react';
import { UploadCloud, FileText } from 'lucide-react';

interface FileDropzoneProps {
  onFilesSelected: (files: File[]) => void;
  uploading?: boolean;
  compact?: boolean;
}

export function FileDropzone({ onFilesSelected, uploading, compact }: FileDropzoneProps) {
  const [dragging, setDragging] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  const handleFiles = (fileList: FileList | null) => {
    if (!fileList || fileList.length === 0) return;
    onFilesSelected(Array.from(fileList));
    if (inputRef.current) inputRef.current.value = '';
  };

  return (
    <div
      onDragOver={(e) => {
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragging(false);
        handleFiles(e.dataTransfer.files);
      }}
      onClick={() => inputRef.current?.click()}
      className={`group cursor-pointer rounded-2xl border-2 border-dashed transition-all ${
        dragging
          ? 'border-indigo-500 bg-indigo-500/10'
          : 'border-slate-300 bg-slate-50/70 hover:border-indigo-400 hover:bg-indigo-50/40 dark:border-slate-700/80 dark:bg-slate-900/50 dark:hover:border-indigo-500/60 dark:hover:bg-indigo-950/20'
      } ${compact ? 'p-4' : 'p-8'}`}
    >
      <input
        ref={inputRef}
        type="file"
        multiple
        accept=".pdf,.csv,.ofx,.qfx,.txt"
        className="hidden"
        onChange={(e) => handleFiles(e.target.files)}
      />
      <div className="flex flex-col items-center text-center">
        <div
          className={`flex items-center justify-center rounded-2xl bg-indigo-500/10 text-indigo-500 transition group-hover:scale-105 dark:text-indigo-400 ${
            compact ? 'mb-2 h-10 w-10' : 'mb-3 h-14 w-14'
          }`}
        >
          {uploading ? (
            <div className="h-6 w-6 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
          ) : (
            <UploadCloud className={compact ? 'h-5 w-5' : 'h-7 w-7'} />
          )}
        </div>
        <p className="text-sm font-semibold text-slate-900 dark:text-slate-100">
          {uploading
            ? 'Parsing & staging documents...'
            : 'Drop credit card statements, bank CSV/OFX, bills, or paystubs here'}
        </p>
        <p className="mt-1 flex items-center gap-1.5 text-xs text-slate-500 dark:text-slate-400">
          <FileText className="h-3.5 w-3.5" />
          Supports PDF, CSV, OFX, QFX, TXT — SHA-256 archived & parsed deterministically
        </p>
      </div>
    </div>
  );
}
