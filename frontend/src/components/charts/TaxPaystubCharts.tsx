import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Legend,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { formatMoney } from '../../lib/format';
import type { Paystub } from '../../lib/types';
import { CHART_BAR_CURSOR, ChartMoneyTooltip } from './shared';

export interface PaystubBreakdownItem {
  name: string;
  value: number;
  color: string;
}

export function PaystubYtdBreakdownChart({ data }: { data: PaystubBreakdownItem[] }) {
  return (
    <div className="h-64 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={data}>
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
          <XAxis
            dataKey="name"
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
          <Tooltip cursor={CHART_BAR_CURSOR} content={<ChartMoneyTooltip />} />
          <Bar dataKey="value" name="Amount" radius={[8, 8, 0, 0]} maxBarSize={48}>
            {data.map((entry, idx) => (
              <Cell key={idx} fill={entry.color} />
            ))}
          </Bar>
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

export function PaystubTrendChart({ paystubs }: { paystubs: Paystub[] }) {
  if (paystubs.length === 0) {
    return (
      <div className="flex h-64 items-center justify-center text-sm text-slate-500">
        No paystubs logged for this year yet.
      </div>
    );
  }

  const ordered = paystubs.slice().reverse();
  const chartData = ordered.map((p) => {
    const taxes =
      p.federal_tax_cents + p.state_tax_cents + p.fica_tax_cents + p.medicare_tax_cents;
    const ret = p.retirement_401k_cents + p.hsa_cents;
    return {
      label: p.pay_date.slice(5),
      fullDate: p.pay_date,
      employer: p.employer,
      net: Number((p.net_pay_cents / 100).toFixed(2)),
      taxes: Number((taxes / 100).toFixed(2)),
      savings: Number((ret / 100).toFixed(2)),
      grossCents: p.gross_pay_cents,
    };
  });

  return (
    <div className="h-64 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={chartData} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
          <XAxis
            dataKey="label"
            minTickGap={16}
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
                    | { fullDate?: string; employer?: string; grossCents?: number }
                    | undefined;
                  return row
                    ? `${row.fullDate ?? ''} (${row.employer ?? ''}) • Gross ${formatMoney(row.grossCents ?? 0)}`
                    : '';
                }}
              />
            }
          />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Bar dataKey="net" name="Net Take-Home" stackId="ps" fill="#10b981" maxBarSize={32} />
          <Bar dataKey="taxes" name="Taxes" stackId="ps" fill="#f43f5e" maxBarSize={32} />
          <Bar
            dataKey="savings"
            name="401(k) + HSA"
            stackId="ps"
            fill="#6366f1"
            radius={[6, 6, 0, 0]}
            maxBarSize={32}
          />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

export interface TaxYoyChartRow {
  year: string;
  agi: number;
  totalTax: number;
}

export function TaxYoyAgiChart({ data }: { data: TaxYoyChartRow[] }) {
  return (
    <div className="h-64 w-full">
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={data}>
          <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.12)" vertical={false} />
          <XAxis dataKey="year" tick={{ fill: '#94a3b8', fontSize: 12 }} axisLine={false} />
          <YAxis
            tick={{ fill: '#94a3b8', fontSize: 11 }}
            axisLine={false}
            tickFormatter={(v) => `$${(v / 1000).toFixed(0)}k`}
          />
          <Tooltip cursor={CHART_BAR_CURSOR} content={<ChartMoneyTooltip />} />
          <Legend wrapperStyle={{ fontSize: 12 }} />
          <Bar dataKey="agi" name="AGI" fill="#6366f1" radius={[6, 6, 0, 0]} maxBarSize={40} />
          <Bar
            dataKey="totalTax"
            name="Total Federal Tax"
            fill="#f43f5e"
            radius={[6, 6, 0, 0]}
            maxBarSize={40}
          />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}
