import { Check, Layers, Sparkles, X } from 'lucide-react';

export interface SimilarPropagationPrompt {
  txId: string;
  merchant: string;
  merchantPattern: string;
  categoryId: string | null;
  categoryName: string;
  isTransfer: boolean;
  matchingIds: string[];
  uncategorizedIds: string[];
  otherCount: number;
  uncategorizedCount: number;
}

interface SimilarPropagationBannerProps {
  prompt: SimilarPropagationPrompt;
  applying: boolean;
  onApply: (mode: 'all' | 'uncategorized' | 'all_and_rule') => void;
  onDismiss: () => void;
}

export function SimilarPropagationBanner({
  prompt,
  applying,
  onApply,
  onDismiss,
}: SimilarPropagationBannerProps) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-3">
      <div className="flex items-center gap-2.5 text-xs">
        <Layers className="h-4 w-4 shrink-0 text-indigo-400" />
        <span className="text-slate-700 dark:text-slate-200">
          Updated <strong>{prompt.merchant}</strong> →{' '}
          <strong className="text-indigo-600 dark:text-indigo-300">
            {prompt.categoryName}
            {prompt.isTransfer ? ' (Transfer)' : ''}
          </strong>
          . Found{' '}
          <strong>
            {prompt.otherCount} other matching transaction{prompt.otherCount === 1 ? '' : 's'}
          </strong>{' '}
          for{' '}
          <code className="rounded bg-indigo-500/15 px-1.5 py-0.5 font-mono text-[11px]">
            {prompt.merchantPattern}
          </code>
          .
        </span>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={applying}
          onClick={() => onApply('all')}
          className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-indigo-500 disabled:opacity-50"
        >
          <Check className="h-3.5 w-3.5" />
          Apply to all {prompt.otherCount}
        </button>
        {prompt.uncategorizedCount > 0 && prompt.uncategorizedCount < prompt.otherCount && (
          <button
            type="button"
            disabled={applying}
            onClick={() => onApply('uncategorized')}
            className="rounded-lg border border-indigo-500/40 bg-indigo-500/10 px-2.5 py-1.5 text-xs font-semibold text-indigo-600 transition hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-300"
          >
            Only {prompt.uncategorizedCount} uncategorized
          </button>
        )}
        <button
          type="button"
          disabled={applying}
          onClick={() => onApply('all_and_rule')}
          className="inline-flex items-center gap-1 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-emerald-500 disabled:opacity-50"
        >
          <Sparkles className="h-3.5 w-3.5" />
          Apply to all {prompt.otherCount} &amp; Save Rule
        </button>
        <button
          type="button"
          onClick={onDismiss}
          title="Dismiss"
          className="rounded-lg p-1 text-slate-400 hover:bg-slate-200/60 hover:text-slate-600 dark:hover:bg-slate-800 dark:hover:text-slate-200"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
