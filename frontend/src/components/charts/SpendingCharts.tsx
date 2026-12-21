import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Legend,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { formatMoney, formatMonthLabel, formatPct, formatShortMonth } from '../../lib/format';
import type {
  BillStatusItem,
  CategorySpendItem,
  MonthlyTrendPoint,
  TransactionMonthlyBucket,
} from '../../lib/types';
import { CHART_BAR_CURSOR, ChartMoneyTooltip } from './shared';

interface CashflowChartRow {
  month: string;
  label: string;
  fullLabel: string;
  income: number;
  spending: number;
  incomeCents: number;
  spendingCents: number;
  netCents: number;
  savingsRatePct: number;
  savedInvestedCents: number;
}

function CashflowTooltip({
  active,
  payload,
}: {
  active?: boolean;
  payload?: { payload?: CashflowChartRow }[];
}) {
  if (!active || !payload || payload.length === 0 || !payload[0]?.payload) return null;
  const row = payload[0].payload;
  return (
    <div className="rounded-xl border border-slate-800 bg-slate-900/95 px-3.5 py-2.5 text-xs text-slate-100 shadow-xl">
      <div className="mb-1.5 font-semibold text-white">{row.fullLabel}</div>
      <div className="space-y-1 font-mono-num">
        <div className="flex items-center justify-between gap-4">
          <span className="flex items-center gap-1.5 text-slate-300">
            <span className="h-2 w-2 rounded-full bg-emerald-500" />
            Income
          </span>
          <span className="font-semibold text-emerald-400">{formatMoney(row.incomeCents)}</span>
        </div>
        <div className="flex items-center justify-between gap-4">
          <span className="flex items-center gap-1.5 text-slate-300">
            <span className="h-2 w-2 rounded-full bg-rose-500" />
            Spending
          </span>
          <span className="font-semibold text-rose-400">{formatMoney(row.spendingCents)}</span>
        </div>
        <div className="mt-1 flex items-center justify-between gap-4 border-t border-slate-800 pt-1">
          <span className="text-slate-400">Net Cashflow</span>
          <span
            className={`font-semibold ${row.netCents >= 0 ? 'text-sky-400' : 'text-rose-400'}`}
          >
            {formatMoney(row.netCents, { showSign: true })}
          </span>
        </div>
        {row.incomeCents > 0 && (
          <div className="flex items-center justify-between gap-4 text-[11px] text-slate-400">
            <span>Savings Rate</span>
            <span>{formatPct(row.savingsRatePct)}</span>
          </div>
        )}
        {row.savedInvestedCents !== 0 && (
          <div className="flex items-center justify-between gap-4 text-[11px] text-slate-400">
            <span>Saved & Invested</span>
            <span>{formatMoney(row.savedInvestedCents)}</span>
          </div>
        )}
      </div>
    </div>
  );
}

export function CashflowTrendChart({
  data,
  activeMonth,
  onSelectMonth,
}: {
  data: MonthlyTrendPoint[];
  activeMonth?: string;
  onSelectMonth?: (month: string) => void;
}) {
  const chartData: CashflowChartRow[] = data.map((d) => ({
    month: d.month,
    label: formatShortMonth(d.month),
    fullLabel: formatMonthLabel(d.month),
    income: Number((d.income_cents / 100).toFixed(2)),
    spending: Number((d.spending_cents / 100).toFixed(2)),
    incomeCents: d.income_cents,
    spendingCents: d.spending_cents,
    netCents: d.net_cents,
    savingsRatePct: d.savings_rate_pct,
    savedInvestedCents: d.saved_invested_cents,
  }));

  if (chartData.length === 0) {
    return (
      <div className="flex h-72 items-center justify-center text-sm text-slate-500">
        No cashflow data for this timeframe yet.
      </div>
    );
  }

  const handleBarClick = (entry: { month?: string; payload?: { month?: string } } | undefined) => {
    const targetMonth = entry?.month ?? entry?.payload?.month;
    if (onSelectMonth && targetMonth) {
      onSelectMonth(targetMonth);
    }
  };

  return (
    <div className="h-72 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={chartData} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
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
            tickFormatter={(v) => `$${v >= 1000 ? `${(v / 1000).toFixed(0)}k` : v}`}
          />
          <Tooltip content={<CashflowTooltip />} cursor={{ fill: 'rgba(148,163,184,0.08)' }} />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Bar
            dataKey="income"
            name="Income"
            fill="#10b981"
            radius={[6, 6, 0, 0]}
            maxBarSize={28}
            className={onSelectMonth ? 'cursor-pointer' : undefined}
            onClick={(entry) => handleBarClick(entry as unknown as { month?: string })}
          >
            {chartData.map((entry) => (
              <Cell
                key={`inc-${entry.month}`}
                fill="#10b981"
                fillOpacity={activeMonth && entry.month !== activeMonth ? 0.55 : 1}
              />
            ))}
          </Bar>
          <Bar
            dataKey="spending"
            name="Spending"
            fill="#f43f5e"
            radius={[6, 6, 0, 0]}
            maxBarSize={28}
            className={onSelectMonth ? 'cursor-pointer' : undefined}
            onClick={(entry) => handleBarClick(entry as unknown as { month?: string })}
          >
            {chartData.map((entry) => (
              <Cell
                key={`spd-${entry.month}`}
                fill="#f43f5e"
                fillOpacity={activeMonth && entry.month !== activeMonth ? 0.55 : 1}
              />
            ))}
          </Bar>
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

export function CategoryDonutChart({
  items,
  emptyLabel = 'No spending recorded for this timeframe yet.',
  onSelectCategory,
}: {
  items: CategorySpendItem[];
  emptyLabel?: string;
  onSelectCategory?: (item: CategorySpendItem) => void;
}) {
  const topItems = items.slice(0, 8);
  const top = topItems.map((i) => ({
    name: i.category_name,
    value: Number((i.spent_cents / 100).toFixed(2)),
    color: i.color,
    item: i,
  }));

  if (top.length === 0) {
    return (
      <div className="flex h-56 items-center justify-center text-sm text-slate-500">
        {emptyLabel}
      </div>
    );
  }

  return (
    <div className="h-56 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <PieChart>
          <Pie
            data={top}
            dataKey="value"
            nameKey="name"
            cx="50%"
            cy="50%"
            innerRadius={56}
            outerRadius={86}
            paddingAngle={2}
            stroke="none"
            className={onSelectCategory ? 'cursor-pointer outline-none' : undefined}
            onClick={(_entry, idx) => {
              if (onSelectCategory && topItems[idx]) {
                onSelectCategory(topItems[idx]);
              }
            }}
          >
            {top.map((entry, idx) => (
              <Cell
                key={idx}
                fill={entry.color}
                className={
                  onSelectCategory
                    ? 'cursor-pointer outline-none transition-opacity hover:opacity-85'
                    : undefined
                }
              />
            ))}
          </Pie>
          <Tooltip content={<ChartMoneyTooltip />} />
        </PieChart>
      </ResponsiveContainer>
    </div>
  );
}

export function FilteredMonthlyBarChart({
  data,
  onSelectMonth,
}: {
  data: TransactionMonthlyBucket[];
  onSelectMonth?: (month: string) => void;
}) {
  const hasIncome = data.some((d) => d.income_cents > 0);
  const hasSpending = data.some((d) => d.spending_cents > 0);
  const chartData = data.map((d) => ({
    month: d.month,
    label: formatShortMonth(d.month),
    fullLabel: formatMonthLabel(d.month),
    income: Number((d.income_cents / 100).toFixed(2)),
    spending: Number((d.spending_cents / 100).toFixed(2)),
    count: d.count,
  }));

  if (chartData.length === 0) {
    return (
      <div className="flex h-60 items-center justify-center text-sm text-slate-500">
        No matching transactions to chart for this filter.
      </div>
    );
  }

  return (
    <div className="h-60 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={chartData} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
          <XAxis
            dataKey="label"
            minTickGap={18}
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
          />
          <YAxis
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            tickFormatter={(v) => `$${Math.abs(v) >= 1000 ? `${(v / 1000).toFixed(1)}k` : v}`}
          />
          <Tooltip
            cursor={CHART_BAR_CURSOR}
            content={
              <ChartMoneyTooltip
                titleFormatter={(_label, items) => {
                  const row = items?.[0]?.payload as { fullLabel?: string; count?: number } | undefined;
                  return row ? `${row.fullLabel ?? ''} (${row.count ?? 0} tx)` : '';
                }}
              />
            }
          />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          {hasSpending && (
            <Bar
              dataKey="spending"
              name="Spending"
              fill="#f43f5e"
              radius={[6, 6, 0, 0]}
              maxBarSize={32}
              className={onSelectMonth ? 'cursor-pointer' : undefined}
              onClick={(entry) => {
                const m = (entry as unknown as { month?: string })?.month;
                if (onSelectMonth && m) onSelectMonth(m);
              }}
            />
          )}
          {hasIncome && (
            <Bar
              dataKey="income"
              name="Inflow"
              fill="#10b981"
              radius={[6, 6, 0, 0]}
              maxBarSize={32}
              className={onSelectMonth ? 'cursor-pointer' : undefined}
              onClick={(entry) => {
                const m = (entry as unknown as { month?: string })?.month;
                if (onSelectMonth && m) onSelectMonth(m);
              }}
            />
          )}
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

export interface RankedBarItem {
  key: string;
  label: string;
  amountCents: number;
  count: number;
  color?: string;
}

export function RankedBreakdownBarChart({
  items,
  emptyLabel = 'No matching data to chart.',
  defaultColor = '#6366f1',
  onSelectItem,
}: {
  items: RankedBarItem[];
  emptyLabel?: string;
  defaultColor?: string;
  onSelectItem?: (item: RankedBarItem) => void;
}) {
  const top = items.filter((i) => i.amountCents > 0).slice(0, 10);
  if (top.length === 0) {
    return (
      <div className="flex h-60 items-center justify-center text-sm text-slate-500">
        {emptyLabel}
      </div>
    );
  }

  const chartData = top.map((item) => ({
    ...item,
    shortLabel: item.label.length > 22 ? `${item.label.slice(0, 20)}…` : item.label,
    dollars: Number((item.amountCents / 100).toFixed(2)),
  }));

  const height = Math.max(220, chartData.length * 30 + 28);

  return (
    <div style={{ height }} className="w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart
          data={chartData}
          layout="vertical"
          margin={{ top: 4, right: 20, left: 8, bottom: 4 }}
        >
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" horizontal={false} />
          <XAxis
            type="number"
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            tickFormatter={(v) => `$${v >= 1000 ? `${(v / 1000).toFixed(1)}k` : v}`}
          />
          <YAxis
            type="category"
            dataKey="shortLabel"
            width={145}
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
          />
          <Tooltip
            cursor={CHART_BAR_CURSOR}
            content={
              <ChartMoneyTooltip
                titleFormatter={(_label, payload) => {
                  const row = payload?.[0]?.payload as { label?: string; count?: number } | undefined;
                  return row ? `${row.label ?? ''} (${row.count ?? 0} tx)` : '';
                }}
              />
            }
          />
          <Bar
            dataKey="dollars"
            name="Total"
            radius={[0, 6, 6, 0]}
            maxBarSize={20}
            className={onSelectItem ? 'cursor-pointer' : undefined}
            onClick={(entry) => {
              const row = entry as unknown as RankedBarItem | undefined;
              if (onSelectItem && row?.key) onSelectItem(row);
            }}
          >
            {chartData.map((entry, idx) => (
              <Cell key={`${entry.key}-${idx}`} fill={entry.color || defaultColor} />
            ))}
          </Bar>
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

export function BillsBreakdownChart({ bills }: { bills: BillStatusItem[] }) {
  const factorFor = (freq: string): number => {
    switch (freq) {
      case 'weekly':
        return 52 / 12;
      case 'biweekly':
        return 26 / 12;
      case 'quarterly':
        return 1 / 3;
      case 'semiannual':
        return 1 / 6;
      case 'annual':
        return 1 / 12;
      default:
        return 1;
    }
  };

  const normalized = bills
    .map((b) => {
      const f = factorFor(b.bill.frequency);
      const offsetMonthly = Math.round(b.bill.offset_cents * f);
      const netMonthly = b.monthly_equivalent_cents;
      return {
        item: b,
        netMonthly,
        offsetMonthly,
        grossMonthly: netMonthly + offsetMonthly,
      };
    })
    .sort((a, b) => b.grossMonthly - a.grossMonthly)
    .slice(0, 12);

  if (normalized.length === 0) {
    return (
      <div className="flex h-56 items-center justify-center text-sm text-slate-500">
        No bills match the current filter.
      </div>
    );
  }

  const chartData = normalized.map(({ item, netMonthly, offsetMonthly }) => ({
    name: item.bill.name.length > 20 ? `${item.bill.name.slice(0, 18)}…` : item.bill.name,
    fullName: item.bill.name,
    frequency: item.bill.frequency,
    net: Number((netMonthly / 100).toFixed(2)),
    offset: Number((offsetMonthly / 100).toFixed(2)),
    status: item.status === 'not_due' ? (item.cycle_paid ? 'paid for cycle' : 'off-cycle') : item.status,
  }));

  const height = Math.max(210, chartData.length * 28 + 32);

  return (
    <div style={{ height }} className="w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart
          data={chartData}
          layout="vertical"
          margin={{ top: 4, right: 20, left: 8, bottom: 4 }}
        >
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" horizontal={false} />
          <XAxis
            type="number"
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            tickFormatter={(v) => `$${v}`}
          />
          <YAxis
            type="category"
            dataKey="name"
            width={140}
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickLine={false}
          />
          <Tooltip
            cursor={CHART_BAR_CURSOR}
            content={
              <ChartMoneyTooltip
                titleFormatter={(_l, payload) => {
                  const row = payload?.[0]?.payload as
                    | { fullName?: string; frequency?: string; status?: string }
                    | undefined;
                  return row
                    ? `${row.fullName ?? ''} · ${row.frequency ?? 'monthly'} (${row.status ?? ''})`
                    : '';
                }}
              />
            }
          />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Bar dataKey="net" name="Net Monthly Eq." stackId="b" fill="#6366f1" maxBarSize={18} />
          <Bar
            dataKey="offset"
            name="Card Credit Offset"
            stackId="b"
            fill="#10b981"
            radius={[0, 6, 6, 0]}
            maxBarSize={18}
          />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}
