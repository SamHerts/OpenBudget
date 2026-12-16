import { formatMoney } from '../../lib/format';

export const CHART_BAR_CURSOR = { fill: 'rgba(148, 163, 184, 0.10)' };

export interface RechartsPayloadEntry {
  name?: string;
  value?: number | string;
  color?: string;
  fill?: string;
  payload?: Record<string, unknown>;
}

/**
 * High-contrast dark tooltip shared across all charts so Recharts never falls back
 * to black `#000` item text on Pie/Cell charts or dark backgrounds.
 */
export function ChartMoneyTooltip({
  active,
  payload,
  label,
  titleFormatter,
}: {
  active?: boolean;
  payload?: RechartsPayloadEntry[];
  label?: string | number;
  titleFormatter?: (label: string | number | undefined, payload: RechartsPayloadEntry[]) => string;
}) {
  if (!active || !payload || payload.length === 0) return null;
  const heading = titleFormatter
    ? titleFormatter(label, payload)
    : label !== undefined && label !== ''
      ? String(label)
      : undefined;

  return (
    <div className="rounded-xl border border-slate-700/80 bg-slate-900/95 px-3.5 py-2.5 text-xs text-slate-100 shadow-xl">
      {heading && <div className="mb-1.5 font-semibold text-white">{heading}</div>}
      <div className="space-y-1 font-mono-num">
        {payload.map((entry, idx) => {
          const numVal = typeof entry.value === 'number' ? entry.value : Number(entry.value ?? 0);
          const rawColor =
            (entry.payload?.color as string | undefined) ||
            entry.color ||
            entry.fill ||
            '#818cf8';
          const dotColor = rawColor === '#000' || rawColor === '#000000' ? '#818cf8' : rawColor;
          return (
            <div
              key={`${entry.name ?? 'item'}-${idx}`}
              className="flex items-center justify-between gap-4"
            >
              <span className="flex items-center gap-1.5 text-slate-300">
                <span
                  className="h-2 w-2 shrink-0 rounded-full"
                  style={{ backgroundColor: dotColor }}
                />
                <span>{entry.name ?? 'Total'}</span>
              </span>
              <span className="font-semibold text-white">
                {formatMoney(Math.round(numVal * 100))}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}
