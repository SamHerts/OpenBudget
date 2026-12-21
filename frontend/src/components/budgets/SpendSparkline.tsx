import { useState } from 'react';
import { formatMoney, formatShortMonth } from '../../lib/format';

interface SpendSparklineProps {
  months: string[];
  values: number[];
  /** Default monthly budget, drawn as a dashed reference line. */
  budgetCents: number | null;
  color: string;
  /** Month currently viewed (drawn at full strength). */
  activeMonth: string;
  categoryName: string;
}

const W = 132;
const H = 32;
const GAP = 2;

/** Twelve-month spend bars for one category with the budget as a reference line. */
export function SpendSparkline({
  months,
  values,
  budgetCents,
  color,
  activeMonth,
  categoryName,
}: SpendSparklineProps) {
  const [hover, setHover] = useState<number | null>(null);
  const max = Math.max(1, budgetCents ?? 0, ...values);
  const barW = (W - GAP * (values.length - 1)) / Math.max(values.length, 1);
  const y = (v: number) => H - (v / max) * (H - 2);
  const hovered = hover !== null ? { month: months[hover], value: values[hover] } : null;

  return (
    <div className="relative" onMouseLeave={() => setHover(null)}>
      <svg
        width={W}
        height={H}
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label={`${categoryName} spending, last ${months.length} months`}
      >
        {values.map((v, i) => {
          const x = i * (barW + GAP);
          const h = Math.max(v > 0 ? 2 : 0, H - y(v));
          const over = budgetCents !== null && v > budgetCents;
          const isActive = months[i] === activeMonth;
          return (
            <g key={months[i]}>
              <rect
                x={x}
                y={H - h}
                width={barW}
                height={h}
                rx={Math.min(2, barW / 2)}
                fill={over ? '#f43f5e' : color}
                opacity={hover === i || isActive ? 1 : 0.45}
              />
              {/* Hit target spans the full column height. */}
              <rect
                x={x - GAP / 2}
                y={0}
                width={barW + GAP}
                height={H}
                fill="transparent"
                onMouseEnter={() => setHover(i)}
              />
            </g>
          );
        })}
        {budgetCents !== null && budgetCents > 0 && (
          <line
            x1={0}
            x2={W}
            y1={y(budgetCents)}
            y2={y(budgetCents)}
            className="stroke-slate-400 dark:stroke-slate-500"
            strokeWidth={1}
            strokeDasharray="3 2"
            pointerEvents="none"
          />
        )}
      </svg>
      {hovered && (
        <div className="pointer-events-none absolute bottom-full left-1/2 z-10 mb-1 -translate-x-1/2 whitespace-nowrap rounded-lg border border-slate-200 bg-white px-2 py-1 text-[11px] shadow-lg dark:border-slate-700 dark:bg-slate-900">
          <span className="text-slate-500">{formatShortMonth(hovered.month)}</span>{' '}
          <span className="font-mono-num font-semibold">{formatMoney(hovered.value)}</span>
          {budgetCents !== null && (
            <span className="text-slate-500"> / {formatMoney(budgetCents)}</span>
          )}
        </div>
      )}
    </div>
  );
}
