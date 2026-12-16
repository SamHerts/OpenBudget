import React from 'react';
import { ChevronRight } from 'lucide-react';

interface KpiCardProps {
  label: string;
  value: string;
  subtext?: string;
  trend?: { label: string; tone: 'positive' | 'negative' | 'neutral' };
  icon?: React.ReactNode;
  accent?: 'indigo' | 'emerald' | 'rose' | 'amber' | 'sky';
  onClick?: () => void;
  actionHint?: string;
}

const accentBg: Record<NonNullable<KpiCardProps['accent']>, string> = {
  indigo: 'bg-indigo-500/10 text-indigo-500 dark:text-indigo-400',
  emerald: 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400',
  rose: 'bg-rose-500/10 text-rose-600 dark:text-rose-400',
  amber: 'bg-amber-500/10 text-amber-600 dark:text-amber-400',
  sky: 'bg-sky-500/10 text-sky-600 dark:text-sky-400',
};

const trendClasses = {
  positive: 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400',
  negative: 'bg-rose-500/10 text-rose-600 dark:text-rose-400',
  neutral: 'bg-slate-500/10 text-slate-600 dark:text-slate-400',
};

export function KpiCard({
  label,
  value,
  subtext,
  trend,
  icon,
  accent = 'indigo',
  onClick,
  actionHint,
}: KpiCardProps) {
  const content = (
    <>
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium uppercase tracking-wider text-slate-500 dark:text-slate-400">
          {label}
        </span>
        {icon && (
          <div className={`flex h-8 w-8 items-center justify-center rounded-xl ${accentBg[accent]}`}>
            {icon}
          </div>
        )}
      </div>
      <div className="mt-3 flex items-baseline justify-between gap-2">
        <div className="font-mono-num text-2xl font-bold tracking-tight text-slate-900 dark:text-white">
          {value}
        </div>
        {trend && (
          <span
            className={`rounded-full px-2 py-0.5 text-xs font-medium font-mono-num ${trendClasses[trend.tone]}`}
          >
            {trend.label}
          </span>
        )}
      </div>
      {(subtext || onClick) && (
        <div className="mt-1.5 flex items-center justify-between gap-2">
          <p className="text-xs text-slate-500 dark:text-slate-400">{subtext ?? ''}</p>
          {onClick && (
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-slate-400 transition group-hover:translate-x-0.5 group-hover:text-indigo-500 dark:group-hover:text-indigo-400" />
          )}
        </div>
      )}
    </>
  );

  if (onClick) {
    return (
      <button
        type="button"
        onClick={onClick}
        title={actionHint}
        className="group w-full cursor-pointer rounded-2xl border border-slate-200/80 bg-white p-5 text-left shadow-xs transition hover:border-indigo-500/50 hover:shadow-md focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500 dark:border-slate-800/80 dark:bg-slate-900/80 dark:hover:border-indigo-500/50"
      >
        {content}
      </button>
    );
  }

  return (
    <div className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-xs transition hover:border-slate-300 dark:border-slate-800/80 dark:bg-slate-900/80 dark:hover:border-slate-700">
      {content}
    </div>
  );
}
