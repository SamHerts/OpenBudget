import type { ProjectionSettingsPayload } from './types';

export const IRS_401K_LIMIT_2026_CENTS = 2_450_000; // $24,500
export const IRS_IRA_LIMIT_2026_CENTS = 700_000; // $7,000

export interface ProjectionYearPoint {
  yearIndex: number;
  calendarYear: number;
  age: number;
  annualSalaryCents: number;
  annualEmployeeContribCents: number;
  annualEmployerMatchCents: number;
  // Nominal values
  totalBalanceCents: number;
  startingPrincipalCents: number;
  cumulativeYourContribCents: number;
  cumulativeEmployerMatchCents: number;
  cumulativeEmployerMatchValueCents: number; // employer match + its compounded growth
  cumulativeGrowthCents: number;
  // Inflation-adjusted ("Today's Dollars") values
  realTotalBalanceCents: number;
  realStartingPrincipalCents: number;
  realCumulativeYourContribCents: number;
  realCumulativeEmployerMatchCents: number;
  realCumulativeEmployerMatchValueCents: number;
  realCumulativeGrowthCents: number;
  // Safe withdrawal income
  monthlyIncomeNominalCents: number;
  monthlyIncomeRealCents: number;
}

export interface UnclaimedMatchInfo {
  currentEmployeePct: number;
  matchCapPct: number;
  extraEmployeeMonthlyCents: number;
  extraEmployerMatchMonthlyCents: number;
  extraEmployerMatchAnnualCents: number;
}

export interface MonthlyBreakdownSummary {
  employee401kMonthlyCents: number;
  employerMatchMonthlyCents: number;
  iraMonthlyCents: number;
  brokerageMonthlyCents: number;
  hsaMonthlyCents: number;
  extraMonthlyCents: number;
  annualLumpSumCents: number;
  totalYourMonthlyCents: number;
  totalAllMonthlyCents: number;
  annualEmployee401kCents: number;
  exceedsIrs401kLimit: boolean;
  exceedsIrsIraLimit: boolean;
  unclaimedMatch: UnclaimedMatchInfo | null;
}

export interface ProjectionSimulationResult {
  points: ProjectionYearPoint[];
  baselinePoints: ProjectionYearPoint[]; // Same settings with extra_monthly_cents = 0
  conservativePoints: ProjectionYearPoint[]; // expected_return_bps - 200
  optimisticPoints: ProjectionYearPoint[]; // expected_return_bps + 200
  monthlyBreakdown: MonthlyBreakdownSummary;
  finalPoint: ProjectionYearPoint;
  baselineFinalPoint: ProjectionYearPoint;
}

/**
 * Compute Year-1 monthly contribution breakdown & unclaimed employer match analysis.
 */
export function computeMonthlyBreakdown(
  settings: ProjectionSettingsPayload
): MonthlyBreakdownSummary {
  const annualSalary = Math.max(0, settings.annual_salary_cents);
  const rawAnnual401k =
    settings.employee_401k_mode === 'percent'
      ? Math.round((annualSalary * Math.max(0, settings.employee_401k_bps)) / 10_000)
      : Math.max(0, settings.employee_401k_monthly_cents) * 12;

  const exceedsIrs401kLimit = rawAnnual401k > IRS_401K_LIMIT_2026_CENTS;
  const effectiveAnnual401k = settings.enforce_irs_401k_cap
    ? Math.min(rawAnnual401k, IRS_401K_LIMIT_2026_CENTS)
    : rawAnnual401k;
  const employee401kMonthlyCents = Math.round(effectiveAnnual401k / 12);

  const effectiveEmpPctBps =
    annualSalary > 0 ? (effectiveAnnual401k / annualSalary) * 10_000 : 0;

  let annualEmployerMatch = 0;
  let unclaimedMatch: UnclaimedMatchInfo | null = null;

  if (settings.employer_match_mode === 'formula') {
    const capBps = Math.max(0, settings.employer_match_cap_bps);
    const rateBps = Math.max(0, settings.employer_match_rate_bps);
    const baseBps = Math.max(0, settings.employer_base_bps);

    const matchedEmpBps = Math.min(effectiveEmpPctBps, capBps);
    const matchedDollars = (annualSalary * (matchedEmpBps / 10_000) * (rateBps / 10_000));
    const baseDollars = annualSalary * (baseBps / 10_000);
    annualEmployerMatch = Math.round(matchedDollars + baseDollars);

    if (annualSalary > 0 && rateBps > 0 && capBps > 0 && effectiveEmpPctBps + 5 < capBps) {
      const gapBps = capBps - effectiveEmpPctBps;
      const extraEmpAnnual = Math.round((annualSalary * gapBps) / 10_000);
      const extraMatchAnnual = Math.round((extraEmpAnnual * rateBps) / 10_000);
      if (extraMatchAnnual >= 1200) {
        unclaimedMatch = {
          currentEmployeePct: Number((effectiveEmpPctBps / 100).toFixed(2)),
          matchCapPct: Number((capBps / 100).toFixed(2)),
          extraEmployeeMonthlyCents: Math.round(extraEmpAnnual / 12),
          extraEmployerMatchMonthlyCents: Math.round(extraMatchAnnual / 12),
          extraEmployerMatchAnnualCents: extraMatchAnnual,
        };
      }
    }
  } else {
    annualEmployerMatch = Math.max(0, settings.employer_match_monthly_cents) * 12;
  }

  const employerMatchMonthlyCents = Math.round(annualEmployerMatch / 12);
  const iraMonthlyCents = Math.max(0, settings.ira_monthly_cents);
  const brokerageMonthlyCents = Math.max(0, settings.brokerage_monthly_cents);
  const hsaMonthlyCents = Math.max(0, settings.hsa_monthly_cents);
  const extraMonthlyCents = Math.max(0, settings.extra_monthly_cents);
  const annualLumpSumCents = Math.max(0, settings.annual_lump_sum_cents);

  const totalYourMonthlyCents =
    employee401kMonthlyCents +
    iraMonthlyCents +
    brokerageMonthlyCents +
    hsaMonthlyCents +
    extraMonthlyCents;

  return {
    employee401kMonthlyCents,
    employerMatchMonthlyCents,
    iraMonthlyCents,
    brokerageMonthlyCents,
    hsaMonthlyCents,
    extraMonthlyCents,
    annualLumpSumCents,
    totalYourMonthlyCents,
    totalAllMonthlyCents: totalYourMonthlyCents + employerMatchMonthlyCents,
    annualEmployee401kCents: effectiveAnnual401k,
    exceedsIrs401kLimit,
    exceedsIrsIraLimit: iraMonthlyCents * 12 > IRS_IRA_LIMIT_2026_CENTS,
    unclaimedMatch,
  };
}

function runTrajectory(
  startingBalanceCents: number,
  settings: ProjectionSettingsPayload,
  returnDeltaBps: number,
  extraMonthlyOverrideCents?: number
): ProjectionYearPoint[] {
  const startAge = Math.max(16, Math.min(95, Math.round(settings.current_age)));
  const endAge = Math.max(startAge + 1, Math.min(100, Math.round(settings.retirement_age)));
  const years = endAge - startAge;
  const startCalYear = new Date().getFullYear();

  const annualReturn = (settings.expected_return_bps + returnDeltaBps) / 10_000;
  const monthlyRate = Math.pow(1 + Math.max(-0.95, annualReturn), 1 / 12) - 1;
  const inflationRate = Math.max(0, settings.inflation_bps) / 10_000;
  const salaryGrowth = Math.max(0, settings.salary_growth_bps) / 10_000;
  const swrRate = Math.max(0.01, settings.safe_withdrawal_bps / 10_000);

  const extraMonthly =
    extraMonthlyOverrideCents !== undefined
      ? Math.max(0, extraMonthlyOverrideCents)
      : Math.max(0, settings.extra_monthly_cents);

  const startBal = Math.max(0, startingBalanceCents);
  let balance = startBal;
  let matchCompoundedBalance = 0;
  let cumYourContrib = 0;
  let cumEmployerMatch = 0;
  let salary = Math.max(0, settings.annual_salary_cents);
  let irs401kCap = IRS_401K_LIMIT_2026_CENTS;

  const makePoint = (
    yearIndex: number,
    annualSalaryCents: number,
    annualEmpCents: number,
    annualMatchCents: number
  ): ProjectionYearPoint => {
    const deflator = Math.pow(1 + inflationRate, yearIndex);
    const total = Math.round(balance);
    const yourC = Math.round(cumYourContrib);
    const matchC = Math.round(cumEmployerMatch);
    const matchVal = Math.round(matchCompoundedBalance);
    const growth = total - startBal - yourC - matchC;

    const realTotal = Math.round(total / deflator);
    const realStart = Math.round(startBal / deflator);
    const realYour = Math.round(yourC / deflator);
    const realMatch = Math.round(matchC / deflator);
    const realMatchVal = Math.round(matchVal / deflator);
    const realGrowth = realTotal - realStart - realYour - realMatch;

    return {
      yearIndex,
      calendarYear: startCalYear + yearIndex,
      age: startAge + yearIndex,
      annualSalaryCents: Math.round(annualSalaryCents),
      annualEmployeeContribCents: Math.round(annualEmpCents),
      annualEmployerMatchCents: Math.round(annualMatchCents),
      totalBalanceCents: total,
      startingPrincipalCents: startBal,
      cumulativeYourContribCents: yourC,
      cumulativeEmployerMatchCents: matchC,
      cumulativeEmployerMatchValueCents: matchVal,
      cumulativeGrowthCents: growth,
      realTotalBalanceCents: realTotal,
      realStartingPrincipalCents: realStart,
      realCumulativeYourContribCents: realYour,
      realCumulativeEmployerMatchCents: realMatch,
      realCumulativeEmployerMatchValueCents: realMatchVal,
      realCumulativeGrowthCents: realGrowth,
      monthlyIncomeNominalCents: Math.round((total * swrRate) / 12),
      monthlyIncomeRealCents: Math.round((realTotal * swrRate) / 12),
    };
  };

  const points: ProjectionYearPoint[] = [makePoint(0, salary, 0, 0)];

  for (let y = 1; y <= years; y++) {
    if (y > 1) {
      salary *= 1 + salaryGrowth;
      irs401kCap *= 1 + inflationRate;
    }

    const rawAnnual401k =
      settings.employee_401k_mode === 'percent'
        ? (salary * Math.max(0, settings.employee_401k_bps)) / 10_000
        : Math.max(0, settings.employee_401k_monthly_cents) * 12;

    const annual401k = settings.enforce_irs_401k_cap
      ? Math.min(rawAnnual401k, irs401kCap)
      : rawAnnual401k;
    const monthly401k = annual401k / 12;

    let annualMatch = 0;
    if (settings.employer_match_mode === 'formula') {
      const empPct = salary > 0 ? annual401k / salary : 0;
      const capPct = Math.max(0, settings.employer_match_cap_bps) / 10_000;
      const matchRate = Math.max(0, settings.employer_match_rate_bps) / 10_000;
      const basePct = Math.max(0, settings.employer_base_bps) / 10_000;
      annualMatch = salary * (Math.min(empPct, capPct) * matchRate + basePct);
    } else {
      annualMatch = Math.max(0, settings.employer_match_monthly_cents) * 12;
    }
    const monthlyMatch = annualMatch / 12;

    const monthlyOtherPersonal =
      Math.max(0, settings.ira_monthly_cents) +
      Math.max(0, settings.brokerage_monthly_cents) +
      Math.max(0, settings.hsa_monthly_cents) +
      extraMonthly;

    const monthlyPersonalTotal = monthly401k + monthlyOtherPersonal;

    for (let m = 0; m < 12; m++) {
      balance = balance * (1 + monthlyRate) + monthlyPersonalTotal + monthlyMatch;
      matchCompoundedBalance = matchCompoundedBalance * (1 + monthlyRate) + monthlyMatch;
      cumYourContrib += monthlyPersonalTotal;
      cumEmployerMatch += monthlyMatch;
    }

    const lump = Math.max(0, settings.annual_lump_sum_cents);
    if (lump > 0) {
      balance += lump;
      cumYourContrib += lump;
    }

    points.push(makePoint(y, salary, monthlyPersonalTotal * 12 + lump, annualMatch));
  }

  return points;
}

export function simulateRetirementProjection(
  startingBalanceCents: number,
  settings: ProjectionSettingsPayload
): ProjectionSimulationResult {
  const monthlyBreakdown = computeMonthlyBreakdown(settings);
  const points = runTrajectory(startingBalanceCents, settings, 0);
  const baselinePoints =
    settings.extra_monthly_cents > 0
      ? runTrajectory(startingBalanceCents, settings, 0, 0)
      : points;
  const conservativePoints = runTrajectory(startingBalanceCents, settings, -200);
  const optimisticPoints = runTrajectory(startingBalanceCents, settings, 200);

  return {
    points,
    baselinePoints,
    conservativePoints,
    optimisticPoints,
    monthlyBreakdown,
    finalPoint: points[points.length - 1],
    baselineFinalPoint: baselinePoints[baselinePoints.length - 1],
  };
}
