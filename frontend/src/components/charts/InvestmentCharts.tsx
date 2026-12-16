import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  ComposedChart,
  Legend,
  Line,
  Pie,
  PieChart,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { formatMoney, formatShortMonth } from '../../lib/format';
import type { ProjectionSimulationResult } from '../../lib/investmentProjections';
import type {
  AllocationBucket,
  InvestmentAccountSummary,
  InvestmentPerformancePoint,
  InvestmentStatementView,
} from '../../lib/types';
import { CHART_BAR_CURSOR, ChartMoneyTooltip } from './shared';

const ACCOUNT_PALETTE = [
  '#10b981',
  '#6366f1',
  '#0ea5e9',
  '#f59e0b',
  '#a855f7',
  '#ec4899',
  '#14b8a6',
  '#f97316',
];

function formatAxisDollar(v: number): string {
  const abs = Math.abs(v);
  const sign = v < 0 ? '-' : '';
  if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(1)}M`;
  if (abs >= 1_000) return `${sign}$${(abs / 1_000).toFixed(0)}k`;
  return `${sign}$${abs.toFixed(0)}`;
}

export type PortfolioHistoryMode = 'by_type' | 'by_account' | 'total';

export function PortfolioHistoryChart({
  data,
  accounts,
  mode = 'by_type',
  selectedAccountId,
  heightClass = 'h-72',
}: {
  data: InvestmentPerformancePoint[];
  accounts: InvestmentAccountSummary[];
  mode?: PortfolioHistoryMode;
  selectedAccountId?: string | null;
  heightClass?: string;
}) {
  if (data.length === 0) {
    return (
      <div className={`flex ${heightClass} items-center justify-center text-sm text-slate-500`}>
        No historical investment balances recorded yet.
      </div>
    );
  }

  const visibleAccounts = selectedAccountId
    ? accounts.filter((a) => a.account.id === selectedAccountId)
    : accounts;

  const chartData = data.map((p) => {
    const row: Record<string, string | number> = {
      label: formatShortMonth(p.month),
      rawMonth: p.month,
      retirement: Number((p.retirement_cents / 100).toFixed(2)),
      brokerage: Number((p.brokerage_cents / 100).toFixed(2)),
      hsa: Number((p.hsa_cents / 100).toFixed(2)),
      total: Number(
        (
          (selectedAccountId ? (p.by_account[selectedAccountId] ?? 0) : p.total_value_cents) / 100
        ).toFixed(2)
      ),
    };
    for (const acc of visibleAccounts) {
      row[`acct_${acc.account.id}`] = Number(((p.by_account[acc.account.id] ?? 0) / 100).toFixed(2));
    }
    return row;
  });

  const showDots = chartData.length <= 4;
  const effectiveMode: PortfolioHistoryMode = selectedAccountId ? 'total' : mode;

  return (
    <div className={`${heightClass} w-full`}>
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={chartData} margin={{ top: 10, right: 12, left: 0, bottom: 0 }}>
          <defs>
            <linearGradient id="invGradRet" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="#10b981" stopOpacity={0.45} />
              <stop offset="95%" stopColor="#10b981" stopOpacity={0.05} />
            </linearGradient>
            <linearGradient id="invGradBrok" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="#6366f1" stopOpacity={0.45} />
              <stop offset="95%" stopColor="#6366f1" stopOpacity={0.05} />
            </linearGradient>
            <linearGradient id="invGradHsa" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="#f59e0b" stopOpacity={0.45} />
              <stop offset="95%" stopColor="#f59e0b" stopOpacity={0.05} />
            </linearGradient>
          </defs>
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
          <XAxis
            dataKey="label"
            minTickGap={22}
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
          />
          <YAxis
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            tickFormatter={formatAxisDollar}
          />
          <Tooltip content={<ChartMoneyTooltip />} />
          <Legend wrapperStyle={{ fontSize: 12 }} />

          {effectiveMode === 'total' && (
            <Area
              type="monotone"
              dataKey="total"
              name={
                selectedAccountId
                  ? (visibleAccounts[0]?.account.name ?? 'Account Value')
                  : 'Total Portfolio'
              }
              stroke="#6366f1"
              strokeWidth={2.5}
              fill="url(#invGradBrok)"
              dot={showDots ? { r: 3.5, fill: '#6366f1' } : false}
            />
          )}

          {effectiveMode === 'by_type' && (
            <>
              <Area
                type="monotone"
                dataKey="retirement"
                name="Retirement (401k / IRA)"
                stackId="port"
                stroke="#10b981"
                fill="url(#invGradRet)"
                dot={showDots ? { r: 3, fill: '#10b981' } : false}
              />
              <Area
                type="monotone"
                dataKey="brokerage"
                name="Brokerage"
                stackId="port"
                stroke="#6366f1"
                fill="url(#invGradBrok)"
                dot={showDots ? { r: 3, fill: '#6366f1' } : false}
              />
              {data.some((p) => p.hsa_cents > 0) && (
                <Area
                  type="monotone"
                  dataKey="hsa"
                  name="HSA"
                  stackId="port"
                  stroke="#f59e0b"
                  fill="url(#invGradHsa)"
                  dot={showDots ? { r: 3, fill: '#f59e0b' } : false}
                />
              )}
            </>
          )}

          {effectiveMode === 'by_account' &&
            visibleAccounts.map((acc, idx) => {
              const color = ACCOUNT_PALETTE[idx % ACCOUNT_PALETTE.length];
              return (
                <Area
                  key={acc.account.id}
                  type="monotone"
                  dataKey={`acct_${acc.account.id}`}
                  name={acc.account.name}
                  stackId="accts"
                  stroke={color}
                  fill={color}
                  fillOpacity={0.22}
                  dot={showDots ? { r: 3, fill: color } : false}
                />
              );
            })}
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}

export function PerformanceAttributionChart({
  statements,
  heightClass = 'h-72',
}: {
  statements: InvestmentStatementView[];
  heightClass?: string;
}) {
  if (statements.length === 0) {
    return (
      <div className={`flex ${heightClass} items-center justify-center text-sm text-slate-500`}>
        Import or log investment statements to see contribution vs. market gain attribution.
      </div>
    );
  }

  // Group statements chronologically by YYYY-MM
  const byMonth = new Map<
    string,
    {
      month: string;
      yourContrib: number;
      employerMatch: number;
      dividends: number;
      marketGain: number;
    }
  >();

  const chronological = statements.slice().reverse();
  for (const s of chronological) {
    const ym = s.statement_date.slice(0, 7);
    const cur = byMonth.get(ym) ?? {
      month: ym,
      yourContrib: 0,
      employerMatch: 0,
      dividends: 0,
      marketGain: 0,
    };
    cur.yourContrib += s.employee_contributions_cents;
    cur.employerMatch += s.employer_contributions_cents;
    cur.dividends += s.dividends_cents;
    // Separate dividends from market price change when both are reported so there's no double-counting
    const priceOnlyGain = s.gain_loss_cents - s.dividends_cents;
    cur.marketGain += priceOnlyGain;
    byMonth.set(ym, cur);
  }

  const chartData = Array.from(byMonth.values())
    .slice(-12)
    .map((m) => ({
      label: formatShortMonth(m.month),
      yourContrib: Number((m.yourContrib / 100).toFixed(2)),
      employerMatch: Number((m.employerMatch / 100).toFixed(2)),
      dividends: Number((m.dividends / 100).toFixed(2)),
      marketGain: Number((m.marketGain / 100).toFixed(2)),
    }));

  return (
    <div className={`${heightClass} w-full`}>
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={chartData} margin={{ top: 10, right: 12, left: 0, bottom: 0 }}>
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
          <XAxis
            dataKey="label"
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
          />
          <YAxis
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            tickFormatter={formatAxisDollar}
          />
          <ReferenceLine y={0} stroke="rgba(148,163,184,0.35)" />
          <Tooltip cursor={CHART_BAR_CURSOR} content={<ChartMoneyTooltip />} />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Bar dataKey="yourContrib" name="Your Contributions" fill="#6366f1" maxBarSize={28} radius={[4, 4, 0, 0]} />
          <Bar dataKey="employerMatch" name="Employer Match" fill="#f59e0b" maxBarSize={28} radius={[4, 4, 0, 0]} />
          <Bar dataKey="dividends" name="Dividends" fill="#0ea5e9" maxBarSize={28} radius={[4, 4, 0, 0]} />
          <Bar dataKey="marketGain" name="Market Gain / Loss" fill="#10b981" maxBarSize={28} radius={[4, 4, 0, 0]} />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

export function AllocationDonutChart({
  buckets,
  centerLabel,
  centerValueCents,
  activeKey,
  onSelectKey,
}: {
  buckets: AllocationBucket[];
  centerLabel: string;
  centerValueCents: number;
  activeKey?: string | null;
  onSelectKey?: (key: string) => void;
}) {
  if (buckets.length === 0) {
    return (
      <div className="flex h-52 items-center justify-center text-sm text-slate-500">
        No allocation data yet.
      </div>
    );
  }

  const pieData = buckets.map((b) => ({
    key: b.key,
    name: b.label,
    value: Number((b.value_cents / 100).toFixed(2)),
    color: b.color,
    pct: b.pct,
  }));

  return (
    <div className="grid items-center gap-4 sm:grid-cols-12">
      <div className="relative h-52 sm:col-span-5">
        <ResponsiveContainer width="100%" height="100%">
          <PieChart>
            <Pie
              data={pieData}
              dataKey="value"
              nameKey="name"
              cx="50%"
              cy="50%"
              innerRadius={56}
              outerRadius={82}
              paddingAngle={2}
              onClick={(entry) => {
                if (onSelectKey && entry?.key) onSelectKey(String(entry.key));
              }}
              className={onSelectKey ? 'cursor-pointer' : undefined}
            >
              {pieData.map((entry) => (
                <Cell
                  key={entry.key}
                  fill={entry.color}
                  fillOpacity={!activeKey || activeKey === entry.key ? 1 : 0.3}
                  stroke="rgba(15,23,42,0.4)"
                />
              ))}
            </Pie>
            <Tooltip content={<ChartMoneyTooltip />} />
          </PieChart>
        </ResponsiveContainer>
        <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
          <span className="text-[10px] font-medium uppercase tracking-wider text-slate-500">
            {centerLabel}
          </span>
          <span className="font-mono-num text-sm font-bold">
            {formatMoney(centerValueCents, { compact: true })}
          </span>
        </div>
      </div>

      <div className="space-y-1.5 sm:col-span-7">
        {buckets.map((b) => {
          const isSelected = activeKey === b.key;
          return (
            <button
              key={b.key}
              type="button"
              onClick={() => onSelectKey?.(b.key)}
              disabled={!onSelectKey}
              className={`flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-left text-xs transition ${
                isSelected
                  ? 'bg-indigo-500/15 ring-1 ring-indigo-500/40'
                  : onSelectKey
                    ? 'hover:bg-slate-100 dark:hover:bg-slate-800/70'
                    : ''
              }`}
            >
              <span className="flex min-w-0 items-center gap-2">
                <span
                  className="h-2.5 w-2.5 shrink-0 rounded-full"
                  style={{ backgroundColor: b.color }}
                />
                <span className="truncate font-medium text-slate-700 dark:text-slate-200">
                  {b.label}
                </span>
              </span>
              <span className="ml-2 flex shrink-0 items-center gap-2 font-mono-num">
                <span className="text-slate-500">{b.pct.toFixed(1)}%</span>
                <span className="font-semibold text-slate-900 dark:text-slate-100">
                  {formatMoney(b.value_cents, { compact: true })}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

export type ProjectionChartMode = 'breakdown' | 'sensitivity';

export function RetirementProjectionChart({
  simulation,
  chartMode,
  useRealDollars,
  expectedReturnPct,
  hasExtraBoost,
}: {
  simulation: ProjectionSimulationResult;
  chartMode: ProjectionChartMode;
  useRealDollars: boolean;
  expectedReturnPct: number;
  hasExtraBoost: boolean;
}) {
  const chartData = simulation.points.map((pt, idx) => {
    const base = simulation.baselinePoints[idx] ?? pt;
    const cons = simulation.conservativePoints[idx] ?? pt;
    const opt = simulation.optimisticPoints[idx] ?? pt;

    const toDollars = (cents: number) => Number((cents / 100).toFixed(2));
    const total = useRealDollars ? pt.realTotalBalanceCents : pt.totalBalanceCents;
    const startP = useRealDollars ? pt.realStartingPrincipalCents : pt.startingPrincipalCents;
    const yourC = useRealDollars ? pt.realCumulativeYourContribCents : pt.cumulativeYourContribCents;
    const matchC = useRealDollars
      ? pt.realCumulativeEmployerMatchCents
      : pt.cumulativeEmployerMatchCents;
    const growthC = Math.max(0, total - startP - yourC - matchC);
    const baselineTotal = useRealDollars ? base.realTotalBalanceCents : base.totalBalanceCents;
    const consTotal = useRealDollars ? cons.realTotalBalanceCents : cons.totalBalanceCents;
    const optTotal = useRealDollars ? opt.realTotalBalanceCents : opt.totalBalanceCents;
    const monthlyInc = useRealDollars ? pt.monthlyIncomeRealCents : pt.monthlyIncomeNominalCents;

    return {
      label: `Age ${pt.age}`,
      age: pt.age,
      calendarYear: pt.calendarYear,
      monthlyIncCents: monthlyInc,
      starting: toDollars(startP),
      yourContrib: toDollars(yourC),
      employerMatch: toDollars(matchC),
      growth: toDollars(growthC),
      total: toDollars(total),
      baseline: toDollars(baselineTotal),
      conservative: toDollars(consTotal),
      optimistic: toDollars(optTotal),
    };
  });

  return (
    <div className="h-80 w-full">
      <ResponsiveContainer width="100%" height="100%">
        {chartMode === 'breakdown' ? (
          <ComposedChart data={chartData} margin={{ top: 10, right: 12, left: 4, bottom: 0 }}>
            <defs>
              <linearGradient id="projGradStart" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#0ea5e9" stopOpacity={0.55} />
                <stop offset="95%" stopColor="#0ea5e9" stopOpacity={0.12} />
              </linearGradient>
              <linearGradient id="projGradYou" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#6366f1" stopOpacity={0.55} />
                <stop offset="95%" stopColor="#6366f1" stopOpacity={0.12} />
              </linearGradient>
              <linearGradient id="projGradMatch" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#f59e0b" stopOpacity={0.65} />
                <stop offset="95%" stopColor="#f59e0b" stopOpacity={0.18} />
              </linearGradient>
              <linearGradient id="projGradGrowth" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#10b981" stopOpacity={0.55} />
                <stop offset="95%" stopColor="#10b981" stopOpacity={0.12} />
              </linearGradient>
            </defs>
            <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
            <XAxis
              dataKey="label"
              minTickGap={26}
              tick={{ fill: '#94a3b8', fontSize: 11 }}
              axisLine={false}
              tickLine={false}
            />
            <YAxis
              tick={{ fill: '#94a3b8', fontSize: 11 }}
              axisLine={false}
              tickLine={false}
              tickFormatter={formatAxisDollar}
            />
            <Tooltip
              content={
                <ChartMoneyTooltip
                  titleFormatter={(_lbl, payload) => {
                    const row = payload?.[0]?.payload as
                      | { age?: number; calendarYear?: number; monthlyIncCents?: number }
                      | undefined;
                    if (!row) return '';
                    return `Age ${row.age} (${row.calendarYear}) • Est. ${formatMoney(
                      row.monthlyIncCents ?? 0
                    )}/mo income`;
                  }}
                />
              }
            />
            <Legend wrapperStyle={{ fontSize: 12 }} />
            <Area
              type="monotone"
              dataKey="starting"
              name="Starting Balance"
              stackId="wealth"
              stroke="#0ea5e9"
              fill="url(#projGradStart)"
            />
            <Area
              type="monotone"
              dataKey="yourContrib"
              name="Your Contributions"
              stackId="wealth"
              stroke="#6366f1"
              fill="url(#projGradYou)"
            />
            <Area
              type="monotone"
              dataKey="employerMatch"
              name="Employer Match"
              stackId="wealth"
              stroke="#f59e0b"
              fill="url(#projGradMatch)"
            />
            <Area
              type="monotone"
              dataKey="growth"
              name="Investment Growth"
              stackId="wealth"
              stroke="#10b981"
              fill="url(#projGradGrowth)"
            />
            {hasExtraBoost && (
              <Line
                type="monotone"
                dataKey="baseline"
                name="Baseline (No Extra Input)"
                stroke="#cbd5e1"
                strokeWidth={2}
                strokeDasharray="5 5"
                dot={false}
              />
            )}
          </ComposedChart>
        ) : (
          <AreaChart data={chartData} margin={{ top: 10, right: 12, left: 4, bottom: 0 }}>
            <defs>
              <linearGradient id="projGradOpt" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#10b981" stopOpacity={0.3} />
                <stop offset="95%" stopColor="#10b981" stopOpacity={0.02} />
              </linearGradient>
              <linearGradient id="projGradExp" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#6366f1" stopOpacity={0.35} />
                <stop offset="95%" stopColor="#6366f1" stopOpacity={0.04} />
              </linearGradient>
            </defs>
            <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
            <XAxis
              dataKey="label"
              minTickGap={26}
              tick={{ fill: '#94a3b8', fontSize: 11 }}
              axisLine={false}
              tickLine={false}
            />
            <YAxis
              tick={{ fill: '#94a3b8', fontSize: 11 }}
              axisLine={false}
              tickLine={false}
              tickFormatter={formatAxisDollar}
            />
            <Tooltip
              content={
                <ChartMoneyTooltip
                  titleFormatter={(_lbl, payload) => {
                    const row = payload?.[0]?.payload as
                      | { age?: number; calendarYear?: number }
                      | undefined;
                    return row ? `Age ${row.age} (${row.calendarYear})` : '';
                  }}
                />
              }
            />
            <Legend wrapperStyle={{ fontSize: 12 }} />
            <Area
              type="monotone"
              dataKey="optimistic"
              name={`Optimistic (${(expectedReturnPct + 2).toFixed(1)}%)`}
              stroke="#10b981"
              strokeWidth={2}
              fill="url(#projGradOpt)"
            />
            <Area
              type="monotone"
              dataKey="total"
              name={`Expected (${expectedReturnPct.toFixed(1)}%)`}
              stroke="#6366f1"
              strokeWidth={2.5}
              fill="url(#projGradExp)"
            />
            <Area
              type="monotone"
              dataKey="conservative"
              name={`Conservative (${Math.max(0, expectedReturnPct - 2).toFixed(1)}%)`}
              stroke="#f59e0b"
              strokeWidth={2}
              strokeDasharray="4 4"
              fill="none"
            />
          </AreaChart>
        )}
      </ResponsiveContainer>
    </div>
  );
}
