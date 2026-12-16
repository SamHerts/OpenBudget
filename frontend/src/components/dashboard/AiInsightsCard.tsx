import { Sparkles } from 'lucide-react';
import type { AiStatus, MonthlyAiInsights } from '../../lib/types';

interface AiInsightsCardProps {
  aiStatus: AiStatus | null;
  timeframeLabel: string;
  insights: MonthlyAiInsights | null;
  loadingInsights: boolean;
  onGenerateInsights: () => void;
  onConfigureAi: () => void;
}

export function AiInsightsCard({
  aiStatus,
  timeframeLabel,
  insights,
  loadingInsights,
  onGenerateInsights,
  onConfigureAi,
}: AiInsightsCardProps) {
  return (
    <div className="rounded-2xl border border-indigo-500/25 bg-gradient-to-br from-indigo-500/5 via-white to-emerald-500/5 p-5 dark:from-indigo-950/30 dark:via-slate-900/90 dark:to-emerald-950/20">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-400">
            <Sparkles className="h-4 w-4" />
          </div>
          <div>
            <h2 className="text-sm font-semibold">AI Financial Analysis (Optional)</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              {aiStatus?.enabled
                ? aiStatus.provider === 'openai_compatible'
                  ? `OpenAI-compatible (${aiStatus.analysis_model ?? 'auto'}) — sends only aggregated category totals, never raw account numbers`
                  : `Gemini (${aiStatus.analysis_model ?? 'auto'}) — sends only aggregated category totals, never raw account numbers`
                : 'Currently disabled (100% deterministic local mode). Configure a Local OpenAI-Compatible server or Gemini key in Settings to unlock AI insights.'}
            </p>
          </div>
        </div>
        {aiStatus?.enabled ? (
          <button
            onClick={onGenerateInsights}
            disabled={loadingInsights}
            className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-60"
          >
            <Sparkles className="h-3.5 w-3.5" />
            {loadingInsights ? 'Analyzing...' : `Analyze ${timeframeLabel}`}
          </button>
        ) : (
          <button
            onClick={onConfigureAi}
            className="rounded-xl border border-slate-300 px-3.5 py-1.5 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
          >
            Configure in Settings
          </button>
        )}
      </div>

      {insights && (
        <div className="mt-4 space-y-3 border-t border-slate-200/70 pt-4 dark:border-slate-800">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-sm font-semibold text-indigo-400">{insights.headline}</p>
            <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 font-mono text-[10px] text-indigo-300">
              {insights.model_used}
            </span>
          </div>
          <div className="grid gap-4 md:grid-cols-3">
            <div>
              <div className="mb-1.5 text-xs font-semibold uppercase text-emerald-500">
                Highlights
              </div>
              <ul className="space-y-1 text-xs text-slate-600 dark:text-slate-300">
                {insights.highlights.map((h, i) => (
                  <li key={i}>• {h}</li>
                ))}
              </ul>
            </div>
            <div>
              <div className="mb-1.5 text-xs font-semibold uppercase text-amber-500">
                Watchouts
              </div>
              <ul className="space-y-1 text-xs text-slate-600 dark:text-slate-300">
                {insights.watchouts.map((w, i) => (
                  <li key={i}>• {w}</li>
                ))}
              </ul>
            </div>
            <div>
              <div className="mb-1.5 text-xs font-semibold uppercase text-indigo-400">
                Actionable Tips
              </div>
              <ul className="space-y-1 text-xs text-slate-600 dark:text-slate-300">
                {insights.actionable_tips.map((t, i) => (
                  <li key={i}>• {t}</li>
                ))}
              </ul>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
