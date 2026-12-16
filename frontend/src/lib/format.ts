export function formatMoney(cents: number, opts?: { showSign?: boolean; compact?: boolean }): string {
  const dollars = cents / 100;
  const absDollars = Math.abs(dollars);

  let formatted: string;
  if (opts?.compact && absDollars >= 1000) {
    formatted = new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: 'USD',
      notation: 'compact',
      maximumFractionDigits: 1,
    }).format(absDollars);
  } else {
    formatted = new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: 'USD',
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(absDollars);
  }

  if (cents < 0) return `-${formatted}`;
  if (opts?.showSign && cents > 0) return `+${formatted}`;
  return formatted;
}

export function formatPct(val: number, showSign = false): string {
  const fixed = Math.abs(val).toFixed(1);
  if (val < 0) return `-${fixed}%`;
  if (showSign && val > 0) return `+${fixed}%`;
  return `${fixed}%`;
}

export function currentMonthKey(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  return `${y}-${m}`;
}

export function todayDateKey(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function shiftMonthKey(month: string, delta: number): string {
  const [yStr, mStr] = month.split('-');
  const y = Number.parseInt(yStr, 10);
  const m = Number.parseInt(mStr, 10);
  const total = y * 12 + (m - 1) + delta;
  const ny = Math.floor(total / 12);
  const nm = ((total % 12) + 12) % 12 + 1;
  return `${ny}-${String(nm).padStart(2, '0')}`;
}

export function formatMonthLabel(month: string): string {
  const [y, m] = month.split('-').map(Number);
  if (!y || !m) return month;
  const d = new Date(y, m - 1, 1);
  return d.toLocaleDateString('en-US', { month: 'long', year: 'numeric' });
}

export function formatShortMonth(month: string): string {
  const [y, m] = month.split('-').map(Number);
  if (!y || !m) return month;
  const d = new Date(y, m - 1, 1);
  return d.toLocaleDateString('en-US', { month: 'short', year: '2-digit' });
}

export function monthStartDate(month: string): string {
  return `${month}-01`;
}

export function monthEndDate(month: string): string {
  const [y, m] = month.split('-').map(Number);
  if (!y || !m) return `${month}-28`;
  const lastDay = new Date(y, m, 0).getDate();
  return `${y}-${String(m).padStart(2, '0')}-${String(lastDay).padStart(2, '0')}`;
}

export function accountTypeLabel(t: string): string {
  const map: Record<string, string> = {
    checking: 'Checking',
    savings: 'Savings / HYSA',
    credit_card: 'Credit Card',
    investment: 'Brokerage',
    retirement: 'Retirement (401k/IRA)',
    hsa: 'HSA',
    asset: 'Real Asset',
    loan: 'Loan',
    mortgage: 'Mortgage',
  };
  return map[t] ?? t;
}
