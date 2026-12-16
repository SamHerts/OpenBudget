import { useMemo, useState } from 'react';
import { ArrowUpDown, Pencil, Plus, Search, Trash2, X } from 'lucide-react';
import { formatMoney, formatPct } from '../../lib/format';
import type { AggregatedHolding, InvestmentHoldingView } from '../../lib/types';

type HoldingsViewMode = 'combined' | 'by_account';
type SortField = 'value' | 'weight' | 'gain' | 'gain_pct' | 'income' | 'symbol';

const ASSET_CLASS_BADGE: Record<string, string> = {
  us_equity: 'bg-indigo-500/15 text-indigo-400',
  intl_equity: 'bg-sky-500/15 text-sky-400',
  fixed_income: 'bg-emerald-500/15 text-emerald-400',
  real_estate: 'bg-amber-500/15 text-amber-400',
  commodities: 'bg-yellow-500/15 text-yellow-400',
  cash: 'bg-teal-500/15 text-teal-400',
  other: 'bg-purple-500/15 text-purple-400',
};

function formatQty(q: number): string {
  if (q === 0) return '0';
  if (Math.abs(q - Math.round(q)) < 0.0001) return Math.round(q).toLocaleString();
  return q.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 4 });
}

interface HoldingsBreakdownCardProps {
  holdings: InvestmentHoldingView[];
  aggregatedHoldings: AggregatedHolding[];
  selectedAccountId: string | null;
  assetClassFilter: string | null;
  onChangeAssetClassFilter: (ac: string | null) => void;
  onAddHolding: () => void;
  onEditHolding: (h: InvestmentHoldingView) => void;
  onDeleteHolding: (id: string) => void;
}

export function HoldingsBreakdownCard({
  holdings,
  aggregatedHoldings,
  selectedAccountId,
  assetClassFilter,
  onChangeAssetClassFilter,
  onAddHolding,
  onEditHolding,
  onDeleteHolding,
}: HoldingsBreakdownCardProps) {
  const [viewMode, setViewMode] = useState<HoldingsViewMode>('combined');
  const [search, setSearch] = useState('');
  const [sortField, setSortField] = useState<SortField>('value');
  const [sortDesc, setSortDesc] = useState(true);

  const effectiveMode: HoldingsViewMode = selectedAccountId ? 'by_account' : viewMode;

  const toggleSort = (field: SortField) => {
    if (sortField === field) {
      setSortDesc((d) => !d);
    } else {
      setSortField(field);
      setSortDesc(field !== 'symbol');
    }
  };

  const filteredIndividual = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = holdings.filter((h) => {
      if (selectedAccountId && h.account_id !== selectedAccountId) return false;
      if (assetClassFilter && h.asset_class !== assetClassFilter) return false;
      if (q) {
        const hay = `${h.symbol} ${h.name} ${h.account_name} ${h.asset_class_label}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });

    const totalScopeVal = list.reduce((s, h) => s + h.market_value_cents, 0);
    const enriched = list.map((h) => ({
      ...h,
      scopeWeightPct: totalScopeVal > 0 ? (h.market_value_cents / totalScopeVal) * 100 : 0,
    }));

    enriched.sort((a, b) => {
      let diff = 0;
      switch (sortField) {
        case 'symbol':
          diff = a.symbol.localeCompare(b.symbol);
          break;
        case 'weight':
          diff = a.scopeWeightPct - b.scopeWeightPct;
          break;
        case 'gain':
          diff = (a.unrealized_gain_cents ?? -1e15) - (b.unrealized_gain_cents ?? -1e15);
          break;
        case 'gain_pct':
          diff = (a.unrealized_gain_pct ?? -1e9) - (b.unrealized_gain_pct ?? -1e9);
          break;
        case 'income':
          diff = (a.est_annual_income_cents ?? 0) - (b.est_annual_income_cents ?? 0);
          break;
        case 'value':
        default:
          diff = a.market_value_cents - b.market_value_cents;
          break;
      }
      return sortDesc ? -diff : diff;
    });

    return enriched;
  }, [holdings, selectedAccountId, assetClassFilter, search, sortField, sortDesc]);

  const filteredAggregated = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = aggregatedHoldings.filter((h) => {
      if (assetClassFilter && h.asset_class !== assetClassFilter) return false;
      if (q) {
        const accts = h.accounts.map((a) => a.account_name).join(' ');
        const hay = `${h.symbol} ${h.name} ${accts} ${h.asset_class_label}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });

    list.sort((a, b) => {
      let diff = 0;
      switch (sortField) {
        case 'symbol':
          diff = a.symbol.localeCompare(b.symbol);
          break;
        case 'weight':
          diff = a.portfolio_weight_pct - b.portfolio_weight_pct;
          break;
        case 'gain':
          diff =
            (a.total_unrealized_gain_cents ?? -1e15) - (b.total_unrealized_gain_cents ?? -1e15);
          break;
        case 'gain_pct':
          diff = (a.unrealized_gain_pct ?? -1e9) - (b.unrealized_gain_pct ?? -1e9);
          break;
        case 'income':
          diff = a.total_est_annual_income_cents - b.total_est_annual_income_cents;
          break;
        case 'value':
        default:
          diff = a.total_market_value_cents - b.total_market_value_cents;
          break;
      }
      return sortDesc ? -diff : diff;
    });

    return list;
  }, [aggregatedHoldings, assetClassFilter, search, sortField, sortDesc]);

  const totals = useMemo(() => {
    if (effectiveMode === 'combined') {
      const mv = filteredAggregated.reduce((s, h) => s + h.total_market_value_cents, 0);
      const cb = filteredAggregated.reduce((s, h) => s + (h.total_cost_basis_cents ?? 0), 0);
      const ug = filteredAggregated.reduce((s, h) => s + (h.total_unrealized_gain_cents ?? 0), 0);
      const inc = filteredAggregated.reduce((s, h) => s + h.total_est_annual_income_cents, 0);
      const hasCb = filteredAggregated.some((h) => h.total_cost_basis_cents !== null);
      return { mv, cb, ug, inc, hasCb, count: filteredAggregated.length };
    }
    const mv = filteredIndividual.reduce((s, h) => s + h.market_value_cents, 0);
    const cb = filteredIndividual.reduce((s, h) => s + (h.cost_basis_cents ?? 0), 0);
    const ug = filteredIndividual.reduce((s, h) => s + (h.unrealized_gain_cents ?? 0), 0);
    const inc = filteredIndividual.reduce((s, h) => s + (h.est_annual_income_cents ?? 0), 0);
    const hasCb = filteredIndividual.some((h) => h.cost_basis_cents !== null);
    return { mv, cb, ug, inc, hasCb, count: filteredIndividual.length };
  }, [effectiveMode, filteredAggregated, filteredIndividual]);

  const SortHeader = ({ field, label, right }: { field: SortField; label: string; right?: boolean }) => (
    <th className={`px-3 py-2.5 text-[11px] font-semibold uppercase tracking-wider text-slate-500 ${right ? 'text-right' : 'text-left'}`}>
      <button
        type="button"
        onClick={() => toggleSort(field)}
        className={`inline-flex items-center gap-1 hover:text-indigo-400 ${right ? 'flex-row-reverse' : ''}`}
      >
        <span>{label}</span>
        <ArrowUpDown
          className={`h-3 w-3 ${sortField === field ? 'text-indigo-400' : 'opacity-40'}`}
        />
      </button>
    </th>
  );

  return (
    <div
      data-ai-target="investments-holdings"
      className="rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
    >
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 px-5 py-4 dark:border-slate-800">
        <div>
          <h2 className="text-base font-semibold">Holdings Breakdown</h2>
          <p className="text-xs text-slate-500">
            {effectiveMode === 'combined'
              ? 'Combined exposure by ticker across all accounts'
              : 'Individual positions by account with shares, cost basis, and dividend yield'}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {!selectedAccountId && (
            <div className="flex rounded-xl border border-slate-200 bg-slate-50 p-0.5 text-[11px] font-semibold dark:border-slate-800 dark:bg-slate-950">
              <button
                type="button"
                onClick={() => setViewMode('combined')}
                className={`rounded-lg px-2.5 py-1 transition ${
                  viewMode === 'combined'
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
                }`}
              >
                Combined by Ticker
              </button>
              <button
                type="button"
                onClick={() => setViewMode('by_account')}
                className={`rounded-lg px-2.5 py-1 transition ${
                  viewMode === 'by_account'
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
                }`}
              >
                By Account
              </button>
            </div>
          )}

          <div className="relative">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Filter ticker or fund..."
              className="w-44 rounded-xl border border-slate-300 bg-white py-1.5 pl-8 pr-7 text-xs dark:border-slate-700 dark:bg-slate-950"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch('')}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-200"
              >
                <X className="h-3 w-3" />
              </button>
            )}
          </div>

          <select
            value={assetClassFilter ?? ''}
            onChange={(e) => onChangeAssetClassFilter(e.target.value || null)}
            className="rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
          >
            <option value="">All Asset Classes</option>
            <option value="us_equity">US Equities</option>
            <option value="intl_equity">International Equities</option>
            <option value="fixed_income">Fixed Income / Bonds</option>
            <option value="real_estate">Real Estate (REITs)</option>
            <option value="commodities">Commodities &amp; Gold</option>
            <option value="cash">Cash &amp; Stable Value</option>
            <option value="other">Other</option>
          </select>

          <button
            type="button"
            onClick={onAddHolding}
            className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Holding
          </button>
        </div>
      </div>

      {totals.count === 0 ? (
        <div className="px-5 py-10 text-center text-xs text-slate-500">
          {holdings.length === 0
            ? 'No itemized holdings recorded yet. Sync your archived PDF statements or click "Add Holding" to enter positions manually.'
            : 'No holdings match your current filter.'}
        </div>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50/70 dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <SortHeader field="symbol" label="Security" />
                <th className="px-3 py-2.5 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                  {effectiveMode === 'combined' ? 'Accounts Held In' : 'Account'}
                </th>
                <th className="px-3 py-2.5 text-right text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                  Shares
                </th>
                <th className="px-3 py-2.5 text-right text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                  Price
                </th>
                <SortHeader field="value" label="Market Value" right />
                <SortHeader field="weight" label="Weight" right />
                <SortHeader field="gain" label="Unrealized P/L" right />
                <SortHeader field="income" label="Est. Annual Inc." right />
                {effectiveMode === 'by_account' && (
                  <th className="px-3 py-2.5 text-right text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                    Actions
                  </th>
                )}
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800/70">
              {effectiveMode === 'combined'
                ? filteredAggregated.map((h) => (
                    <tr
                      key={h.symbol}
                      className="transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
                    >
                      <td className="px-3 py-2.5">
                        <div className="flex items-center gap-2">
                          <span className="rounded-lg bg-slate-100 px-2 py-0.5 font-mono-num text-[11px] font-bold text-slate-900 dark:bg-slate-800 dark:text-white">
                            {h.symbol}
                          </span>
                          <span
                            className={`rounded-md px-1.5 py-0.5 text-[10px] font-semibold ${
                              ASSET_CLASS_BADGE[h.asset_class] ?? ASSET_CLASS_BADGE.other
                            }`}
                          >
                            {h.asset_class_label}
                          </span>
                        </div>
                        <div className="mt-0.5 max-w-[260px] truncate text-[11px] text-slate-500">
                          {h.name}
                        </div>
                      </td>
                      <td className="px-3 py-2.5">
                        <div className="flex flex-wrap gap-1">
                          {h.accounts.map((slice) => (
                            <span
                              key={slice.account_id}
                              title={`${slice.account_name}: ${formatQty(slice.quantity)} sh (${formatMoney(slice.market_value_cents)})`}
                              className="rounded-md border border-slate-200 bg-slate-50 px-1.5 py-0.5 text-[10px] text-slate-600 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-300"
                            >
                              {slice.account_name}
                            </span>
                          ))}
                        </div>
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num text-slate-600 dark:text-slate-300">
                        {formatQty(h.total_quantity)}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num text-slate-600 dark:text-slate-300">
                        {formatMoney(h.weighted_price_cents)}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num font-semibold">
                        {formatMoney(h.total_market_value_cents)}
                      </td>
                      <td className="px-3 py-2.5 text-right">
                        <div className="flex items-center justify-end gap-2">
                          <div className="hidden h-1.5 w-14 overflow-hidden rounded-full bg-slate-200 dark:bg-slate-800 sm:block">
                            <div
                              className="h-full rounded-full bg-indigo-500"
                              style={{ width: `${Math.min(100, h.portfolio_weight_pct)}%` }}
                            />
                          </div>
                          <span className="w-11 font-mono-num text-slate-500">
                            {h.portfolio_weight_pct.toFixed(1)}%
                          </span>
                        </div>
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num">
                        {h.total_unrealized_gain_cents !== null ? (
                          <div>
                            <div
                              className={
                                h.total_unrealized_gain_cents >= 0
                                  ? 'font-semibold text-emerald-400'
                                  : 'font-semibold text-rose-400'
                              }
                            >
                              {formatMoney(h.total_unrealized_gain_cents, { showSign: true })}
                            </div>
                            {h.unrealized_gain_pct !== null && (
                              <div className="text-[10px] text-slate-500">
                                {formatPct(h.unrealized_gain_pct, true)}
                              </div>
                            )}
                          </div>
                        ) : (
                          <span className="text-slate-500">—</span>
                        )}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num">
                        {h.total_est_annual_income_cents > 0 ? (
                          <div>
                            <div className="text-sky-400">
                              {formatMoney(h.total_est_annual_income_cents)}
                            </div>
                            {h.effective_yield_pct !== null && (
                              <div className="text-[10px] text-slate-500">
                                {h.effective_yield_pct.toFixed(2)}% yld
                              </div>
                            )}
                          </div>
                        ) : (
                          <span className="text-slate-500">—</span>
                        )}
                      </td>
                    </tr>
                  ))
                : filteredIndividual.map((h) => (
                    <tr
                      key={h.id}
                      className="transition hover:bg-slate-50 dark:hover:bg-slate-800/40"
                    >
                      <td className="px-3 py-2.5">
                        <div className="flex items-center gap-2">
                          <span className="rounded-lg bg-slate-100 px-2 py-0.5 font-mono-num text-[11px] font-bold text-slate-900 dark:bg-slate-800 dark:text-white">
                            {h.symbol}
                          </span>
                          <span
                            className={`rounded-md px-1.5 py-0.5 text-[10px] font-semibold ${
                              ASSET_CLASS_BADGE[h.asset_class] ?? ASSET_CLASS_BADGE.other
                            }`}
                          >
                            {h.asset_class_label}
                          </span>
                        </div>
                        <div className="mt-0.5 max-w-[260px] truncate text-[11px] text-slate-500">
                          {h.name}
                        </div>
                      </td>
                      <td className="px-3 py-2.5">
                        <div className="font-medium text-slate-700 dark:text-slate-200">
                          {h.account_name}
                        </div>
                        <div className="text-[10px] text-slate-500">As of {h.as_of_date}</div>
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num text-slate-600 dark:text-slate-300">
                        {formatQty(h.quantity)}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num text-slate-600 dark:text-slate-300">
                        {formatMoney(h.price_cents)}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num font-semibold">
                        {formatMoney(h.market_value_cents)}
                      </td>
                      <td className="px-3 py-2.5 text-right">
                        <div className="flex items-center justify-end gap-2">
                          <div className="hidden h-1.5 w-14 overflow-hidden rounded-full bg-slate-200 dark:bg-slate-800 sm:block">
                            <div
                              className="h-full rounded-full bg-indigo-500"
                              style={{ width: `${Math.min(100, h.scopeWeightPct)}%` }}
                            />
                          </div>
                          <span className="w-11 font-mono-num text-slate-500">
                            {h.scopeWeightPct.toFixed(1)}%
                          </span>
                        </div>
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num">
                        {h.unrealized_gain_cents !== null ? (
                          <div>
                            <div
                              className={
                                h.unrealized_gain_cents >= 0
                                  ? 'font-semibold text-emerald-400'
                                  : 'font-semibold text-rose-400'
                              }
                            >
                              {formatMoney(h.unrealized_gain_cents, { showSign: true })}
                            </div>
                            {h.cost_basis_cents !== null && (
                              <div className="text-[10px] text-slate-500">
                                Basis {formatMoney(h.cost_basis_cents)}
                                {h.unrealized_gain_pct !== null
                                  ? ` (${formatPct(h.unrealized_gain_pct, true)})`
                                  : ''}
                              </div>
                            )}
                          </div>
                        ) : (
                          <span className="text-slate-500">—</span>
                        )}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num">
                        {h.est_annual_income_cents && h.est_annual_income_cents > 0 ? (
                          <div>
                            <div className="text-sky-400">
                              {formatMoney(h.est_annual_income_cents)}
                            </div>
                            {h.yield_bps !== null && (
                              <div className="text-[10px] text-slate-500">
                                {(h.yield_bps / 100).toFixed(2)}% yld
                              </div>
                            )}
                          </div>
                        ) : (
                          <span className="text-slate-500">—</span>
                        )}
                      </td>
                      <td className="px-3 py-2.5 text-right">
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => onEditHolding(h)}
                            title="Edit holding"
                            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                          >
                            <Pencil className="h-3.5 w-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => onDeleteHolding(h.id)}
                            title="Delete holding"
                            className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
            </tbody>
            <tfoot className="border-t border-slate-200 bg-slate-50/70 font-semibold dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <td className="px-3 py-2.5" colSpan={4}>
                  Total ({totals.count} {effectiveMode === 'combined' ? 'unique ticker' : 'position'}
                  {totals.count === 1 ? '' : 's'})
                </td>
                <td className="px-3 py-2.5 text-right font-mono-num">{formatMoney(totals.mv)}</td>
                <td className="px-3 py-2.5 text-right font-mono-num text-slate-500">100.0%</td>
                <td className="px-3 py-2.5 text-right font-mono-num">
                  {totals.hasCb ? (
                    <span className={totals.ug >= 0 ? 'text-emerald-400' : 'text-rose-400'}>
                      {formatMoney(totals.ug, { showSign: true })}
                    </span>
                  ) : (
                    <span className="text-slate-500">—</span>
                  )}
                </td>
                <td className="px-3 py-2.5 text-right font-mono-num text-sky-400">
                  {totals.inc > 0 ? formatMoney(totals.inc) : '—'}
                </td>
                {effectiveMode === 'by_account' && <td />}
              </tr>
            </tfoot>
          </table>
        </div>
      )}
    </div>
  );
}
