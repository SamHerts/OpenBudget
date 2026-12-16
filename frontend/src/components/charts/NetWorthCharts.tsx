import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { formatMoney, formatShortMonth } from '../../lib/format';
import type { MortgageStatement, NetWorthPoint } from '../../lib/types';
import { CHART_BAR_CURSOR, ChartMoneyTooltip } from './shared';

export function NetWorthStackedChart({
  data,
  heightClass = 'h-80',
}: {
  data: NetWorthPoint[];
  heightClass?: string;
}) {
  const chartData = data.map((p) => ({
    label: formatShortMonth(p.month),
    cash: Number((p.cash_cents / 100).toFixed(2)),
    investments: Number((p.investments_cents / 100).toFixed(2)),
    retirement: Number((p.retirement_cents / 100).toFixed(2)),
    other: Number((p.other_assets_cents / 100).toFixed(2)),
    liabilities: Number((-p.liabilities_cents / 100).toFixed(2)),
    netWorth: Number((p.net_worth_cents / 100).toFixed(2)),
  }));

  if (chartData.length === 0) {
    return (
      <div className={`flex ${heightClass} items-center justify-center text-sm text-slate-500`}>
        No balance snapshots recorded for this timeframe yet.
      </div>
    );
  }

  const showDots = chartData.length <= 3;

  return (
    <div className={`${heightClass} w-full`}>
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={chartData} margin={{ top: 10, right: 12, left: 0, bottom: 0 }}>
          <defs>
            <linearGradient id="gradCash" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="#0ea5e9" stopOpacity={0.45} />
              <stop offset="95%" stopColor="#0ea5e9" stopOpacity={0.05} />
            </linearGradient>
            <linearGradient id="gradInv" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="#6366f1" stopOpacity={0.45} />
              <stop offset="95%" stopColor="#6366f1" stopOpacity={0.05} />
            </linearGradient>
            <linearGradient id="gradRet" x1="0" y1="0" x2="0" y2="1">
              <stop offset="5%" stopColor="#10b981" stopOpacity={0.45} />
              <stop offset="95%" stopColor="#10b981" stopOpacity={0.05} />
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
            tickFormatter={(v) => `$${Math.abs(v) >= 1000 ? `${(v / 1000).toFixed(0)}k` : v}`}
          />
          <Tooltip content={<ChartMoneyTooltip />} />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Area
            type="monotone"
            dataKey="cash"
            name="Cash"
            stackId="assets"
            stroke="#0ea5e9"
            fill="url(#gradCash)"
          />
          <Area
            type="monotone"
            dataKey="investments"
            name="Brokerage"
            stackId="assets"
            stroke="#6366f1"
            fill="url(#gradInv)"
          />
          <Area
            type="monotone"
            dataKey="retirement"
            name="Retirement & HSA"
            stackId="assets"
            stroke="#10b981"
            fill="url(#gradRet)"
          />
          <Area
            type="monotone"
            dataKey="liabilities"
            name="Liabilities"
            stroke="#f43f5e"
            fill="rgba(244,63,94,0.15)"
          />
          <Area
            type="monotone"
            dataKey="netWorth"
            name="Net Worth"
            stroke="#f8fafc"
            strokeWidth={2.5}
            dot={showDots ? { r: 3.5, fill: '#f8fafc' } : false}
            fill="none"
          />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}

export function MortgageBreakdownChart({ statements }: { statements: MortgageStatement[] }) {
  if (statements.length === 0) return null;

  const ordered = statements.slice().reverse().slice(-12);
  const chartData = ordered.map((s) => ({
    label: s.statement_date.slice(0, 7),
    fullDate: s.statement_date,
    principal: Number((s.principal_due_cents / 100).toFixed(2)),
    interest: Number((s.interest_due_cents / 100).toFixed(2)),
    escrow: Number((s.escrow_due_cents / 100).toFixed(2)),
    balanceCents: s.unpaid_principal_cents,
  }));

  return (
    <div className="h-56 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={chartData} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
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
            tickFormatter={(v) => `$${v >= 1000 ? `${(v / 1000).toFixed(1)}k` : v}`}
          />
          <Tooltip
            cursor={CHART_BAR_CURSOR}
            content={
              <ChartMoneyTooltip
                titleFormatter={(_l, payload) => {
                  const row = payload?.[0]?.payload as
                    | { fullDate?: string; balanceCents?: number }
                    | undefined;
                  return row
                    ? `${row.fullDate ?? ''} • Balance ${formatMoney(row.balanceCents ?? 0)}`
                    : '';
                }}
              />
            }
          />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Bar dataKey="principal" name="Principal" stackId="p" fill="#10b981" maxBarSize={36} />
          <Bar dataKey="interest" name="Interest" stackId="p" fill="#f43f5e" maxBarSize={36} />
          <Bar
            dataKey="escrow"
            name="Escrow"
            stackId="p"
            fill="#f59e0b"
            radius={[6, 6, 0, 0]}
            maxBarSize={36}
          />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}
