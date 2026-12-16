import { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  Award,
  Calculator,
  Check,
  RotateCcw,
  Save,
  Sparkles,
  TrendingUp,
} from 'lucide-react';
import { formatMoney } from '../../lib/format';
import {
  IRS_401K_LIMIT_2026_CENTS,
  IRS_IRA_LIMIT_2026_CENTS,
  simulateRetirementProjection,
} from '../../lib/investmentProjections';
import type {
  DetectedContributionDefaults,
  InvestmentAccountSummary,
  ProjectionSettingsPayload,
} from '../../lib/types';
import {
  RetirementProjectionChart,
  type ProjectionChartMode,
} from '../charts/InvestmentCharts';
import { MoneyInput } from '../MoneyInput';

interface RetirementProjectionSectionProps {
  accounts: InvestmentAccountSummary[];
  initialSettings: ProjectionSettingsPayload;
  detectedDefaults: DetectedContributionDefaults;
  onSaveSettings: (settings: ProjectionSettingsPayload) => Promise<void>;
}

const EXTRA_PRESETS = [0, 25_000, 50_000, 100_000, 200_000];

export function RetirementProjectionSection({
  accounts,
  initialSettings,
  detectedDefaults,
  onSaveSettings,
}: RetirementProjectionSectionProps) {
  const [settings, setSettings] = useState<ProjectionSettingsPayload>(initialSettings);
  const [useRealDollars, setUseRealDollars] = useState(true);
  const [chartMode, setChartMode] = useState<ProjectionChartMode>('breakdown');
  const [saving, setSaving] = useState(false);
  const [savedToast, setSavedToast] = useState(false);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    setSettings(initialSettings);
    setDirty(false);
  }, [initialSettings]);

  const update = (patch: Partial<ProjectionSettingsPayload>) => {
    setSettings((prev) => ({ ...prev, ...patch }));
    setDirty(true);
    setSavedToast(false);
  };

  const toggleAccountIncluded = (accountId: string) => {
    setSettings((prev) => {
      const exists = prev.included_account_ids.includes(accountId);
      const next = exists
        ? prev.included_account_ids.filter((id) => id !== accountId)
        : [...prev.included_account_ids, accountId];
      return { ...prev, included_account_ids: next };
    });
    setDirty(true);
    setSavedToast(false);
  };

  const startingBalanceCents = useMemo(() => {
    if (accounts.length === 0) return 0;
    const includedSet = new Set(
      settings.included_account_ids.length > 0
        ? settings.included_account_ids
        : accounts.map((a) => a.account.id)
    );
    return accounts
      .filter((a) => includedSet.has(a.account.id))
      .reduce((sum, a) => sum + Math.max(0, a.account.current_balance_cents), 0);
  }, [accounts, settings.included_account_ids]);

  const simulation = useMemo(
    () => simulateRetirementProjection(startingBalanceCents, settings),
    [startingBalanceCents, settings]
  );

  const mb = simulation.monthlyBreakdown;
  const finalPt = simulation.finalPoint;
  const baseFinalPt = simulation.baselineFinalPoint;

  const finalTotal = useRealDollars ? finalPt.realTotalBalanceCents : finalPt.totalBalanceCents;
  const baseFinalTotal = useRealDollars
    ? baseFinalPt.realTotalBalanceCents
    : baseFinalPt.totalBalanceCents;
  const extraWealthDelta = finalTotal - baseFinalTotal;

  const finalMonthlyInc = useRealDollars
    ? finalPt.monthlyIncomeRealCents
    : finalPt.monthlyIncomeNominalCents;
  const baseMonthlyInc = useRealDollars
    ? baseFinalPt.monthlyIncomeRealCents
    : baseFinalPt.monthlyIncomeNominalCents;

  const finalEmployerDirect = useRealDollars
    ? finalPt.realCumulativeEmployerMatchCents
    : finalPt.cumulativeEmployerMatchCents;
  const finalEmployerCompounded = useRealDollars
    ? finalPt.realCumulativeEmployerMatchValueCents
    : finalPt.cumulativeEmployerMatchValueCents;
  const finalGrowth = useRealDollars
    ? finalPt.realCumulativeGrowthCents
    : finalPt.cumulativeGrowthCents;
  const finalYourContrib = useRealDollars
    ? finalPt.realCumulativeYourContribCents
    : finalPt.cumulativeYourContribCents;

  const yearsHorizon = Math.max(1, settings.retirement_age - settings.current_age);

  const milestones = useMemo(() => {
    const targets = [5, 10, 15, 20, 25, yearsHorizon];
    const unique = Array.from(
      new Set(targets.filter((y) => y > 0 && y <= yearsHorizon))
    ).sort((a, b) => a - b);
    return unique
      .map((y) => simulation.points.find((p) => p.yearIndex === y))
      .filter((p): p is NonNullable<typeof p> => Boolean(p));
  }, [simulation.points, yearsHorizon]);

  const handleResetDefaults = () => {
    const hasSal = detectedDefaults.annual_gross_salary_cents > 0;
    const rawMatchRate = detectedDefaults.implied_employer_match_rate_bps;
    const snappedRate =
      Math.abs(rawMatchRate - 5000) <= 100
        ? 5000
        : Math.abs(rawMatchRate - 10_000) <= 100
          ? 10_000
          : rawMatchRate || 5000;

    update({
      annual_salary_cents: detectedDefaults.annual_gross_salary_cents,
      employee_401k_mode: hasSal ? 'percent' : 'fixed_monthly',
      employee_401k_bps: detectedDefaults.implied_employee_401k_bps || 600,
      employee_401k_monthly_cents: detectedDefaults.monthly_401k_employee_cents,
      employer_match_mode: hasSal ? 'formula' : 'fixed_monthly',
      employer_match_rate_bps: snappedRate,
      employer_match_cap_bps: Math.max(600, detectedDefaults.implied_employee_401k_bps || 600),
      employer_base_bps: 0,
      employer_match_monthly_cents: detectedDefaults.monthly_401k_employer_match_cents,
      ira_monthly_cents: detectedDefaults.monthly_ira_cents,
      hsa_monthly_cents: detectedDefaults.monthly_hsa_cents,
      brokerage_monthly_cents: detectedDefaults.monthly_brokerage_cents,
      extra_monthly_cents: 0,
      annual_lump_sum_cents: 0,
      included_account_ids: accounts.map((a) => a.account.id),
    });
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSaveSettings(settings);
      setDirty(false);
      setSavedToast(true);
      setTimeout(() => setSavedToast(false), 3000);
    } finally {
      setSaving(false);
    }
  };

  const handleCaptureFullMatch = () => {
    if (!mb.unclaimedMatch) return;
    if (settings.employee_401k_mode === 'percent') {
      update({ employee_401k_bps: settings.employer_match_cap_bps });
    } else {
      update({
        employee_401k_monthly_cents:
          settings.employee_401k_monthly_cents + mb.unclaimedMatch.extraEmployeeMonthlyCents,
      });
    }
  };

  return (
    <div
      data-ai-target="investments-projections"
      className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
    >
      {/* Header */}
      <div className="mb-5 flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-4 dark:border-slate-800">
        <div className="flex items-center gap-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-400">
            <Calculator className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-base font-semibold">
              Retirement &amp; Investment Growth Projections
            </h2>
            <p className="text-xs text-slate-500">
              {detectedDefaults.source_note} • Customize your contributions, employer match, and extra
              input to model compound growth
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={handleResetDefaults}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 px-3 py-1.5 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            Reset to Detected
          </button>
          <button
            type="button"
            onClick={() => void handleSave()}
            disabled={saving}
            className={`inline-flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-semibold text-white transition ${
              savedToast
                ? 'bg-emerald-600'
                : dirty
                  ? 'bg-indigo-600 hover:bg-indigo-500'
                  : 'bg-slate-600 hover:bg-slate-500'
            }`}
          >
            {savedToast ? (
              <>
                <Check className="h-3.5 w-3.5" />
                Saved
              </>
            ) : (
              <>
                <Save className="h-3.5 w-3.5" />
                {saving ? 'Saving...' : 'Save Plan'}
              </>
            )}
          </button>
        </div>
      </div>

      {/* Main 12-col interactive layout */}
      <div className="grid gap-6 xl:grid-cols-12">
        {/* LEFT CONTROLS (5 cols) */}
        <div className="space-y-4 xl:col-span-5">
          {/* Card A: Starting Balance & Accounts Included */}
          <div className="rounded-xl border border-slate-200/80 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-950/60">
            <div className="mb-2 flex items-center justify-between">
              <span className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Starting Portfolio Included
              </span>
              <span className="font-mono-num text-sm font-bold text-indigo-400">
                {formatMoney(startingBalanceCents)}
              </span>
            </div>
            {accounts.length > 0 ? (
              <div className="flex flex-wrap gap-1.5">
                {accounts.map((a) => {
                  const checked =
                    settings.included_account_ids.length === 0 ||
                    settings.included_account_ids.includes(a.account.id);
                  return (
                    <button
                      key={a.account.id}
                      type="button"
                      onClick={() => toggleAccountIncluded(a.account.id)}
                      className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-medium transition ${
                        checked
                          ? 'border-indigo-500/40 bg-indigo-500/15 text-indigo-600 dark:text-indigo-300'
                          : 'border-slate-200 bg-white text-slate-400 line-through dark:border-slate-800 dark:bg-slate-900'
                      }`}
                    >
                      <span>{a.account.name}</span>
                      <span className="font-mono-num opacity-80">
                        {formatMoney(a.account.current_balance_cents, { compact: true })}
                      </span>
                    </button>
                  );
                })}
              </div>
            ) : (
              <p className="text-[11px] text-slate-500">
                No investment/retirement accounts yet — projecting from $0 starting balance.
              </p>
            )}
          </div>

          {/* Card B: 401(k) & Employer Match */}
          <div className="rounded-xl border border-slate-200/80 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-950/60">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                401(k) &amp; Employer Match
              </span>
              <span className="font-mono-num text-[11px] text-amber-400">
                Match: +{formatMoney(mb.employerMatchMonthlyCents)}/mo
              </span>
            </div>

            <div className="space-y-3">
              {/* Annual Gross Salary + Raise */}
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block text-[11px] font-medium text-slate-500">
                    Annual Gross Salary ($)
                  </label>
                  <MoneyInput
                    valueCents={settings.annual_salary_cents}
                    onChangeCents={(v) => update({ annual_salary_cents: v })}
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-[11px] font-medium text-slate-500">
                    Annual Salary Growth (%)
                  </label>
                  <input
                    type="number"
                    step="0.5"
                    min="0"
                    max="20"
                    value={(settings.salary_growth_bps / 100).toFixed(1)}
                    onChange={(e) =>
                      update({
                        salary_growth_bps: Math.round(
                          Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                        ),
                      })
                    }
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                  />
                </div>
              </div>

              {/* Employee 401k Input */}
              <div>
                <div className="mb-1 flex items-center justify-between">
                  <label className="text-[11px] font-medium text-slate-500">
                    Your 401(k) Contribution
                  </label>
                  <div className="flex rounded-lg border border-slate-300 bg-white p-0.5 text-[10px] font-semibold dark:border-slate-700 dark:bg-slate-900">
                    <button
                      type="button"
                      onClick={() => update({ employee_401k_mode: 'percent' })}
                      className={`rounded px-2 py-0.5 ${
                        settings.employee_401k_mode === 'percent'
                          ? 'bg-indigo-600 text-white'
                          : 'text-slate-500'
                      }`}
                    >
                      % Salary
                    </button>
                    <button
                      type="button"
                      onClick={() => update({ employee_401k_mode: 'fixed_monthly' })}
                      className={`rounded px-2 py-0.5 ${
                        settings.employee_401k_mode === 'fixed_monthly'
                          ? 'bg-indigo-600 text-white'
                          : 'text-slate-500'
                      }`}
                    >
                      $/Month
                    </button>
                  </div>
                </div>

                {settings.employee_401k_mode === 'percent' ? (
                  <div className="flex items-center gap-3">
                    <input
                      type="range"
                      min="0"
                      max="30"
                      step="0.5"
                      value={settings.employee_401k_bps / 100}
                      onChange={(e) =>
                        update({
                          employee_401k_bps: Math.round(Number.parseFloat(e.target.value) * 100),
                        })
                      }
                      className="flex-1 accent-indigo-500"
                    />
                    <div className="flex items-center gap-1">
                      <input
                        type="number"
                        step="0.5"
                        min="0"
                        max="100"
                        value={(settings.employee_401k_bps / 100).toFixed(1)}
                        onChange={(e) =>
                          update({
                            employee_401k_bps: Math.round(
                              Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                            ),
                          })
                        }
                        className="w-16 rounded-xl border border-slate-300 bg-white px-2 py-1 text-right font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                      />
                      <span className="text-xs text-slate-500">%</span>
                    </div>
                  </div>
                ) : (
                  <MoneyInput
                    valueCents={settings.employee_401k_monthly_cents}
                    onChangeCents={(v) => update({ employee_401k_monthly_cents: v })}
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                  />
                )}
                <div className="mt-1 flex items-center justify-between text-[11px] text-slate-500">
                  <span>
                    Est.{' '}
                    <strong className="font-mono-num text-slate-700 dark:text-slate-200">
                      {formatMoney(mb.employee401kMonthlyCents)}/mo
                    </strong>{' '}
                    ({formatMoney(mb.annualEmployee401kCents)}/yr)
                  </span>
                  <label className="inline-flex cursor-pointer items-center gap-1.5">
                    <input
                      type="checkbox"
                      checked={settings.enforce_irs_401k_cap}
                      onChange={(e) => update({ enforce_irs_401k_cap: e.target.checked })}
                      className="rounded border-slate-400 accent-indigo-600"
                    />
                    <span>Cap at IRS {formatMoney(IRS_401K_LIMIT_2026_CENTS, { compact: true })}</span>
                  </label>
                </div>
                {mb.exceedsIrs401kLimit && (
                  <p className="mt-1 text-[10px] text-amber-400">
                    {settings.enforce_irs_401k_cap
                      ? `Capped at ${formatMoney(IRS_401K_LIMIT_2026_CENTS)}/yr employee limit (employer match does not count against this limit).`
                      : `Exceeds the standard ${formatMoney(IRS_401K_LIMIT_2026_CENTS)}/yr IRS employee deferral cap (catch-up or after-tax allowed).`}
                  </p>
                )}
              </div>

              {/* Employer Match Mode */}
              <div className="border-t border-slate-200/80 pt-3 dark:border-slate-800">
                <div className="mb-1.5 flex items-center justify-between">
                  <label className="text-[11px] font-medium text-slate-500">
                    Employer Match Structure
                  </label>
                  <div className="flex rounded-lg border border-slate-300 bg-white p-0.5 text-[10px] font-semibold dark:border-slate-700 dark:bg-slate-900">
                    <button
                      type="button"
                      onClick={() => update({ employer_match_mode: 'formula' })}
                      className={`rounded px-2 py-0.5 ${
                        settings.employer_match_mode === 'formula'
                          ? 'bg-amber-600 text-white'
                          : 'text-slate-500'
                      }`}
                    >
                      Match Formula
                    </button>
                    <button
                      type="button"
                      onClick={() => update({ employer_match_mode: 'fixed_monthly' })}
                      className={`rounded px-2 py-0.5 ${
                        settings.employer_match_mode === 'fixed_monthly'
                          ? 'bg-amber-600 text-white'
                          : 'text-slate-500'
                      }`}
                    >
                      Fixed $/Mo
                    </button>
                  </div>
                </div>

                {settings.employer_match_mode === 'formula' ? (
                  <div className="grid grid-cols-3 gap-2">
                    <div>
                      <label className="mb-1 block text-[10px] text-slate-500">
                        Match Rate (%)
                      </label>
                      <input
                        type="number"
                        step="5"
                        min="0"
                        max="300"
                        value={Math.round(settings.employer_match_rate_bps / 100)}
                        onChange={(e) =>
                          update({
                            employer_match_rate_bps: Math.round(
                              Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                            ),
                          })
                        }
                        className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                      />
                    </div>
                    <div>
                      <label className="mb-1 block text-[10px] text-slate-500">
                        Up to % Salary
                      </label>
                      <input
                        type="number"
                        step="0.5"
                        min="0"
                        max="50"
                        value={(settings.employer_match_cap_bps / 100).toFixed(1)}
                        onChange={(e) =>
                          update({
                            employer_match_cap_bps: Math.round(
                              Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                            ),
                          })
                        }
                        className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                      />
                    </div>
                    <div>
                      <label className="mb-1 block text-[10px] text-slate-500">
                        Auto Base (%)
                      </label>
                      <input
                        type="number"
                        step="0.5"
                        min="0"
                        max="25"
                        value={(settings.employer_base_bps / 100).toFixed(1)}
                        onChange={(e) =>
                          update({
                            employer_base_bps: Math.round(
                              Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                            ),
                          })
                        }
                        className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                      />
                    </div>
                  </div>
                ) : (
                  <MoneyInput
                    valueCents={settings.employer_match_monthly_cents}
                    onChangeCents={(v) => update({ employer_match_monthly_cents: v })}
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                  />
                )}

                {mb.unclaimedMatch && (
                  <div className="mt-2.5 flex items-start justify-between gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-[11px] text-amber-300">
                    <div className="flex items-start gap-2">
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-400" />
                      <span>
                        Contributing <strong>{mb.unclaimedMatch.currentEmployeePct}%</strong> vs{' '}
                        <strong>{mb.unclaimedMatch.matchCapPct}%</strong> match cap leaves{' '}
                        <strong className="font-mono-num">
                          +{formatMoney(mb.unclaimedMatch.extraEmployerMatchAnnualCents)}/yr
                        </strong>{' '}
                        in free employer match on the table.
                      </span>
                    </div>
                    <button
                      type="button"
                      onClick={handleCaptureFullMatch}
                      className="shrink-0 rounded-lg bg-amber-500/20 px-2 py-1 text-[10px] font-bold text-amber-200 hover:bg-amber-500/30"
                    >
                      Capture Full
                    </button>
                  </div>
                )}
              </div>
            </div>
          </div>

          {/* Card C: Your Additional Input (IRA, Brokerage, HSA, Extra Boost, Lump Sum) */}
          <div className="rounded-xl border border-slate-200/80 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-950/60">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Your Additional Contributions
              </span>
              <span className="font-mono-num text-[11px] font-semibold text-indigo-400">
                Total: {formatMoney(mb.totalAllMonthlyCents)}/mo
              </span>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-[11px] font-medium text-slate-500">
                  IRA Monthly (Roth / Trad)
                </label>
                <MoneyInput
                  valueCents={settings.ira_monthly_cents}
                  onChangeCents={(v) => update({ ira_monthly_cents: v })}
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
                {mb.exceedsIrsIraLimit && (
                  <p className="mt-0.5 text-[10px] text-amber-400">
                    Exceeds {formatMoney(IRS_IRA_LIMIT_2026_CENTS)}/yr single IRA limit
                  </p>
                )}
              </div>
              <div>
                <label className="mb-1 block text-[11px] font-medium text-slate-500">
                  Taxable Brokerage / Mo
                </label>
                <MoneyInput
                  valueCents={settings.brokerage_monthly_cents}
                  onChangeCents={(v) => update({ brokerage_monthly_cents: v })}
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[11px] font-medium text-slate-500">
                  HSA Monthly ($)
                </label>
                <MoneyInput
                  valueCents={settings.hsa_monthly_cents}
                  onChangeCents={(v) => update({ hsa_monthly_cents: v })}
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[11px] font-medium text-slate-500">
                  Annual Lump Sum / Bonus ($)
                </label>
                <MoneyInput
                  valueCents={settings.annual_lump_sum_cents}
                  onChangeCents={(v) => update({ annual_lump_sum_cents: v })}
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
            </div>

            {/* What-If Extra Monthly Input Booster */}
            <div className="mt-3 border-t border-slate-200/80 pt-3 dark:border-slate-800">
              <div className="mb-1.5 flex items-center justify-between">
                <label className="flex items-center gap-1.5 text-[11px] font-semibold text-emerald-500 dark:text-emerald-400">
                  <Sparkles className="h-3.5 w-3.5" />
                  Additional Monthly Input (&quot;What-If&quot; Boost)
                </label>
                <span className="font-mono-num text-xs font-bold text-emerald-400">
                  +{formatMoney(settings.extra_monthly_cents)}/mo
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <MoneyInput
                  valueCents={settings.extra_monthly_cents}
                  onChangeCents={(v) => update({ extra_monthly_cents: v })}
                  className="w-28 rounded-xl border border-emerald-500/40 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:bg-slate-900"
                />
                {EXTRA_PRESETS.map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    onClick={() => update({ extra_monthly_cents: preset })}
                    className={`rounded-lg px-2 py-1 text-[11px] font-semibold transition ${
                      settings.extra_monthly_cents === preset
                        ? 'bg-emerald-600 text-white'
                        : 'border border-slate-200 text-slate-500 hover:bg-slate-100 dark:border-slate-800 dark:hover:bg-slate-800'
                    }`}
                  >
                    +{formatMoney(preset, { compact: true })}
                  </button>
                ))}
              </div>
            </div>
          </div>

          {/* Card D: Timeline & Market Assumptions */}
          <div className="rounded-xl border border-slate-200/80 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-950/60">
            <div className="mb-3 flex items-center justify-between">
              <span className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Horizon &amp; Return Assumptions
              </span>
              <span className="font-mono-num text-[11px] text-slate-500">
                {yearsHorizon} yr horizon
              </span>
            </div>

            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
              <div>
                <label className="mb-1 block text-[10px] font-medium text-slate-500">
                  Current Age
                </label>
                <input
                  type="number"
                  min={18}
                  max={85}
                  value={settings.current_age}
                  onChange={(e) => {
                    const age = Math.max(18, Math.min(85, Number.parseInt(e.target.value, 10) || 30));
                    update({
                      current_age: age,
                      retirement_age: Math.max(age + 1, settings.retirement_age),
                    });
                  }}
                  className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[10px] font-medium text-slate-500">
                  Retirement Age
                </label>
                <input
                  type="number"
                  min={settings.current_age + 1}
                  max={95}
                  value={settings.retirement_age}
                  onChange={(e) =>
                    update({
                      retirement_age: Math.max(
                        settings.current_age + 1,
                        Math.min(95, Number.parseInt(e.target.value, 10) || 65)
                      ),
                    })
                  }
                  className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[10px] font-medium text-slate-500">
                  Exp. Return (%/yr)
                </label>
                <input
                  type="number"
                  step="0.25"
                  min="0"
                  max="20"
                  value={(settings.expected_return_bps / 100).toFixed(2)}
                  onChange={(e) =>
                    update({
                      expected_return_bps: Math.round(
                        Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                      ),
                    })
                  }
                  className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[10px] font-medium text-slate-500">
                  Inflation (%/yr)
                </label>
                <input
                  type="number"
                  step="0.25"
                  min="0"
                  max="12"
                  value={(settings.inflation_bps / 100).toFixed(2)}
                  onChange={(e) =>
                    update({
                      inflation_bps: Math.round(
                        Math.max(0, Number.parseFloat(e.target.value) || 0) * 100
                      ),
                    })
                  }
                  className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[10px] font-medium text-slate-500">
                  Withdrawal Rate (%)
                </label>
                <input
                  type="number"
                  step="0.25"
                  min="1"
                  max="10"
                  value={(settings.safe_withdrawal_bps / 100).toFixed(2)}
                  onChange={(e) =>
                    update({
                      safe_withdrawal_bps: Math.round(
                        Math.max(1, Number.parseFloat(e.target.value) || 4) * 100
                      ),
                    })
                  }
                  className="w-full rounded-xl border border-slate-300 bg-white px-2.5 py-1.5 font-mono-num text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
            </div>
          </div>
        </div>

        {/* RIGHT RESULTS, CHART & MILESTONES (7 cols) */}
        <div className="space-y-4 xl:col-span-7">
          {/* Output KPI Summary Strip */}
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <div className="rounded-xl border border-indigo-500/30 bg-indigo-500/10 p-3.5">
              <div className="text-[11px] font-medium text-indigo-500 dark:text-indigo-300">
                Projected at Age {settings.retirement_age}
              </div>
              <div className="mt-1 font-mono-num text-lg font-bold text-slate-900 dark:text-white">
                {formatMoney(finalTotal, { compact: true })}
              </div>
              <div className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                {useRealDollars ? "Today's dollars" : 'Nominal dollars'}
                {extraWealthDelta > 0 && (
                  <span className="ml-1 font-semibold text-emerald-400">
                    (+{formatMoney(extraWealthDelta, { compact: true })})
                  </span>
                )}
              </div>
            </div>

            <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-3.5">
              <div className="text-[11px] font-medium text-emerald-600 dark:text-emerald-300">
                Est. Monthly Income
              </div>
              <div className="mt-1 font-mono-num text-lg font-bold text-emerald-500 dark:text-emerald-300">
                {formatMoney(finalMonthlyInc)}/mo
              </div>
              <div className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                {(settings.safe_withdrawal_bps / 100).toFixed(1)}% SWR •{' '}
                {formatMoney(finalMonthlyInc * 12, { compact: true })}/yr
                {finalMonthlyInc - baseMonthlyInc > 0 && (
                  <span className="ml-1 font-semibold text-emerald-400">
                    (+{formatMoney(finalMonthlyInc - baseMonthlyInc)}/mo)
                  </span>
                )}
              </div>
            </div>

            <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 p-3.5">
              <div className="flex items-center gap-1 text-[11px] font-medium text-amber-600 dark:text-amber-300">
                <Award className="h-3.5 w-3.5" />
                Employer Match Value
              </div>
              <div className="mt-1 font-mono-num text-lg font-bold text-amber-500 dark:text-amber-300">
                {formatMoney(finalEmployerCompounded, { compact: true })}
              </div>
              <div className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                {formatMoney(finalEmployerDirect, { compact: true })} match + compounding
              </div>
            </div>

            <div className="rounded-xl border border-slate-200/80 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-950">
              <div className="flex items-center gap-1 text-[11px] font-medium text-slate-500">
                <TrendingUp className="h-3.5 w-3.5 text-emerald-400" />
                Compound Growth
              </div>
              <div className="mt-1 font-mono-num text-lg font-bold text-slate-900 dark:text-white">
                {formatMoney(finalGrowth, { compact: true })}
              </div>
              <div className="mt-0.5 text-[11px] text-slate-500">
                {finalTotal > 0 ? `${((finalGrowth / finalTotal) * 100).toFixed(0)}% of ending portfolio` : '—'}
              </div>
            </div>
          </div>

          {/* Chart Card */}
          <div className="rounded-xl border border-slate-200/80 bg-slate-50/40 p-4 dark:border-slate-800 dark:bg-slate-950/40">
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
              <div className="flex rounded-xl border border-slate-200 bg-white p-0.5 text-[11px] font-semibold dark:border-slate-800 dark:bg-slate-900">
                <button
                  type="button"
                  onClick={() => setChartMode('breakdown')}
                  className={`rounded-lg px-2.5 py-1 transition ${
                    chartMode === 'breakdown'
                      ? 'bg-indigo-600 text-white'
                      : 'text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
                  }`}
                >
                  Source Breakdown
                </button>
                <button
                  type="button"
                  onClick={() => setChartMode('sensitivity')}
                  className={`rounded-lg px-2.5 py-1 transition ${
                    chartMode === 'sensitivity'
                      ? 'bg-indigo-600 text-white'
                      : 'text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
                  }`}
                >
                  Return Sensitivity (±2%)
                </button>
              </div>

              <div className="flex rounded-xl border border-slate-200 bg-white p-0.5 text-[11px] font-semibold dark:border-slate-800 dark:bg-slate-900">
                <button
                  type="button"
                  onClick={() => setUseRealDollars(true)}
                  className={`rounded-lg px-2.5 py-1 transition ${
                    useRealDollars
                      ? 'bg-emerald-600 text-white'
                      : 'text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
                  }`}
                >
                  Today&apos;s Dollars
                </button>
                <button
                  type="button"
                  onClick={() => setUseRealDollars(false)}
                  className={`rounded-lg px-2.5 py-1 transition ${
                    !useRealDollars
                      ? 'bg-emerald-600 text-white'
                      : 'text-slate-500 hover:text-slate-900 dark:hover:text-slate-200'
                  }`}
                >
                  Nominal Dollars
                </button>
              </div>
            </div>

            <RetirementProjectionChart
              simulation={simulation}
              chartMode={chartMode}
              useRealDollars={useRealDollars}
              expectedReturnPct={settings.expected_return_bps / 100}
              hasExtraBoost={settings.extra_monthly_cents > 0}
            />

            {/* Contribution Mix Pill Bar */}
            <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-slate-200/70 pt-3 text-[11px] text-slate-500 dark:border-slate-800">
              <span>
                Year-1 Monthly Flow:{' '}
                <strong className="font-mono-num text-indigo-400">
                  {formatMoney(mb.totalYourMonthlyCents)} you
                </strong>{' '}
                +{' '}
                <strong className="font-mono-num text-amber-400">
                  {formatMoney(mb.employerMatchMonthlyCents)} employer match
                </strong>
                {mb.annualLumpSumCents > 0 && (
                  <>
                    {' '}
                    +{' '}
                    <strong className="font-mono-num text-sky-400">
                      {formatMoney(mb.annualLumpSumCents)}/yr lump sum
                    </strong>
                  </>
                )}
              </span>
              <span>
                Final Principal vs Growth:{' '}
                <strong className="font-mono-num text-slate-700 dark:text-slate-200">
                  {formatMoney(
                    (useRealDollars
                      ? finalPt.realStartingPrincipalCents
                      : finalPt.startingPrincipalCents) +
                      finalYourContrib +
                      finalEmployerDirect,
                    { compact: true }
                  )}
                </strong>{' '}
                in →{' '}
                <strong className="font-mono-num text-emerald-400">
                  {formatMoney(finalTotal, { compact: true })}
                </strong>
              </span>
            </div>
          </div>

          {/* Milestone Table */}
          <div className="overflow-x-auto rounded-xl border border-slate-200/80 dark:border-slate-800">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-slate-200 bg-slate-50/70 text-[11px] uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
                <tr>
                  <th className="px-3 py-2">Milestone</th>
                  <th className="px-3 py-2 text-right">Your Contribs</th>
                  <th className="px-3 py-2 text-right">Employer Match</th>
                  <th className="px-3 py-2 text-right">Market Growth</th>
                  <th className="px-3 py-2 text-right">Projected Total</th>
                  <th className="px-3 py-2 text-right">
                    {(settings.safe_withdrawal_bps / 100).toFixed(1)}% Income/Mo
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-200/70 dark:divide-slate-800/70">
                {milestones.map((pt) => {
                  const isRet = pt.yearIndex === yearsHorizon;
                  const yourC = useRealDollars
                    ? pt.realCumulativeYourContribCents
                    : pt.cumulativeYourContribCents;
                  const erC = useRealDollars
                    ? pt.realCumulativeEmployerMatchCents
                    : pt.cumulativeEmployerMatchCents;
                  const grC = useRealDollars ? pt.realCumulativeGrowthCents : pt.cumulativeGrowthCents;
                  const totC = useRealDollars ? pt.realTotalBalanceCents : pt.totalBalanceCents;
                  const incC = useRealDollars
                    ? pt.monthlyIncomeRealCents
                    : pt.monthlyIncomeNominalCents;
                  return (
                    <tr
                      key={pt.yearIndex}
                      className={
                        isRet
                          ? 'bg-indigo-500/8 font-semibold dark:bg-indigo-500/10'
                          : 'hover:bg-slate-50 dark:hover:bg-slate-800/40'
                      }
                    >
                      <td className="px-3 py-2">
                        <span className="font-semibold">
                          {isRet ? `Retirement (Age ${pt.age})` : `${pt.yearIndex} yrs (Age ${pt.age})`}
                        </span>
                        <span className="ml-1.5 text-[10px] text-slate-500">{pt.calendarYear}</span>
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num text-indigo-400">
                        {formatMoney(yourC, { compact: true })}
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num text-amber-400">
                        {formatMoney(erC, { compact: true })}
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num text-emerald-400">
                        {formatMoney(grC, { compact: true })}
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num font-bold">
                        {formatMoney(totC, { compact: true })}
                      </td>
                      <td className="px-3 py-2 text-right font-mono-num text-emerald-400">
                        {formatMoney(incC)}/mo
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </div>
  );
}
