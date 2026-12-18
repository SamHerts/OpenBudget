import type {
  BillFrequency,
  BillStatusItem,
  BillVendorMatchType,
  CreateBillPayload,
  DiscoveredBillCandidate,
  RecurringBill,
} from '../../lib/types';

export interface BillFormState {
  name: string;
  vendor_pattern: string;
  vendor_match_type: BillVendorMatchType;
  expected_amount_cents: number;
  offset_cents: number;
  offset_pattern: string;
  offset_label: string;
  frequency: BillFrequency;
  due_day: number;
  anchor_date: string;
  category_id: string;
  account_id: string;
  autopay: boolean;
  notes: string;
}

export interface CandidateDraft extends BillFormState {
  selected: boolean;
}

export const FREQUENCY_ORDER: BillFrequency[] = [
  'weekly',
  'biweekly',
  'monthly',
  'quarterly',
  'semiannual',
  'annual',
];

export interface FrequencyMeta {
  key: BillFrequency;
  label: string;
  pluralLabel: string;
  shortUnit: string;
  monthlyFactor: number;
  badgeClass: string;
  dotClass: string;
}

export const FREQUENCY_META: Record<BillFrequency, FrequencyMeta> = {
  weekly: {
    key: 'weekly',
    label: 'Weekly',
    pluralLabel: 'Weekly Bills',
    shortUnit: '/wk',
    monthlyFactor: 52 / 12,
    badgeClass: 'bg-cyan-500/15 text-cyan-600 dark:text-cyan-400',
    dotClass: 'bg-cyan-500',
  },
  biweekly: {
    key: 'biweekly',
    label: 'Biweekly',
    pluralLabel: 'Biweekly Bills',
    shortUnit: '/2wk',
    monthlyFactor: 26 / 12,
    badgeClass: 'bg-sky-500/15 text-sky-600 dark:text-sky-400',
    dotClass: 'bg-sky-500',
  },
  monthly: {
    key: 'monthly',
    label: 'Monthly',
    pluralLabel: 'Monthly Bills',
    shortUnit: '/mo',
    monthlyFactor: 1,
    badgeClass: 'bg-indigo-500/15 text-indigo-600 dark:text-indigo-400',
    dotClass: 'bg-indigo-500',
  },
  quarterly: {
    key: 'quarterly',
    label: 'Quarterly',
    pluralLabel: 'Quarterly Bills',
    shortUnit: '/qtr',
    monthlyFactor: 1 / 3,
    badgeClass: 'bg-violet-500/15 text-violet-600 dark:text-violet-400',
    dotClass: 'bg-violet-500',
  },
  semiannual: {
    key: 'semiannual',
    label: 'Semi-Annual',
    pluralLabel: 'Semi-Annual Bills',
    shortUnit: '/6mo',
    monthlyFactor: 1 / 6,
    badgeClass: 'bg-fuchsia-500/15 text-fuchsia-600 dark:text-fuchsia-400',
    dotClass: 'bg-fuchsia-500',
  },
  annual: {
    key: 'annual',
    label: 'Annual',
    pluralLabel: 'Annual Bills',
    shortUnit: '/yr',
    monthlyFactor: 1 / 12,
    badgeClass: 'bg-amber-500/15 text-amber-600 dark:text-amber-400',
    dotClass: 'bg-amber-500',
  },
};

export function normalizeFrequency(raw?: string | null): BillFrequency {
  const f = (raw || 'monthly').trim().toLowerCase();
  if (f === 'weekly' || f === 'biweekly' || f === 'monthly' || f === 'quarterly' || f === 'annual') {
    return f;
  }
  if (f === 'semiannual' || f === 'semi-annual' || f === 'semi_annual' || f === 'biannual') {
    return 'semiannual';
  }
  return 'monthly';
}

export function frequencyMeta(raw?: string | null): FrequencyMeta {
  return FREQUENCY_META[normalizeFrequency(raw)];
}

export function normalizeVendorMatchType(raw?: string | null): BillVendorMatchType {
  const m = (raw || 'contains').trim().toLowerCase();
  if (m === 'starts_with' || m === 'exact' || m === 'regex') {
    return m;
  }
  return 'contains';
}

export const EMPTY_BILL_FORM: BillFormState = {
  name: '',
  vendor_pattern: '',
  vendor_match_type: 'contains',
  expected_amount_cents: 0,
  offset_cents: 0,
  offset_pattern: '',
  offset_label: '',
  frequency: 'monthly',
  due_day: 1,
  anchor_date: '',
  category_id: '',
  account_id: '',
  autopay: true,
  notes: '',
};

export function buildCandidateDraft(c: DiscoveredBillCandidate): CandidateDraft {
  const freq = normalizeFrequency(c.frequency);
  const anchor = freq === 'monthly' ? '' : c.next_expected_date || c.last_paid_date || '';
  return {
    selected: c.confidence >= 0.78,
    name: c.suggested_name,
    vendor_pattern: c.vendor_pattern,
    vendor_match_type: normalizeVendorMatchType(c.vendor_match_type),
    expected_amount_cents: c.expected_amount_cents,
    offset_cents: c.offset_cents,
    offset_pattern: c.offset_pattern,
    offset_label: c.offset_label,
    frequency: freq,
    due_day: c.due_day,
    anchor_date: anchor,
    category_id: c.category_id ?? '',
    account_id: c.account_id ?? '',
    autopay: c.autopay_suggested,
    notes: '',
  };
}

export function billToFormState(
  bill: RecurringBill,
  effectiveAnchorDate?: string | null
): BillFormState {
  const freq = normalizeFrequency(bill.frequency);
  return {
    name: bill.name,
    vendor_pattern: bill.vendor_pattern,
    vendor_match_type: normalizeVendorMatchType(bill.vendor_match_type),
    expected_amount_cents: bill.expected_amount_cents,
    offset_cents: bill.offset_cents,
    offset_pattern: bill.offset_pattern,
    offset_label: bill.offset_label,
    frequency: freq,
    due_day: bill.due_day,
    anchor_date: freq === 'monthly' ? '' : bill.anchor_date || effectiveAnchorDate || '',
    category_id: bill.category_id ?? '',
    account_id: bill.account_id ?? '',
    autopay: bill.autopay === 1,
    notes: bill.notes ?? '',
  };
}

export function parseIsoParts(iso?: string | null): { y: number; m: number; d: number } | null {
  if (!iso) return null;
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso.trim());
  if (!match) return null;
  const y = Number(match[1]);
  const m = Number(match[2]);
  const d = Number(match[3]);
  if (!y || m < 1 || m > 12 || d < 1 || d > 31) return null;
  return { y, m, d };
}

export function billFormToPayload(
  form: BillFormState,
  fallback?: { name: string; vendor_pattern: string }
): CreateBillPayload {
  const name = form.name.trim() || fallback?.name || '';
  const vendor_pattern = form.vendor_pattern.trim() || fallback?.vendor_pattern || name;
  const anchor = form.frequency === 'monthly' ? null : form.anchor_date.trim() || null;
  const anchorParts = parseIsoParts(anchor);
  const due_day = anchorParts ? anchorParts.d : Math.min(31, Math.max(1, form.due_day || 1));

  return {
    name,
    vendor_pattern,
    vendor_match_type: normalizeVendorMatchType(form.vendor_match_type),
    expected_amount_cents: form.expected_amount_cents,
    offset_cents: Math.max(0, form.offset_cents),
    offset_pattern: form.offset_pattern.trim(),
    offset_label: form.offset_label.trim() || form.offset_pattern.trim(),
    frequency: form.frequency,
    due_day,
    anchor_date: anchor,
    category_id: form.category_id || null,
    account_id: form.account_id || null,
    autopay: form.autopay,
    notes: form.notes.trim(),
  };
}

const MONTH_SHORT = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

export function ordinal(n: number): string {
  const s = ['th', 'st', 'nd', 'rd'];
  const v = n % 100;
  return `${n}${s[(v - 20) % 10] || s[v] || s[0]}`;
}

export function formatIsoDate(iso?: string | null, opts?: { includeYear?: boolean }): string {
  const parts = parseIsoParts(iso);
  if (!parts) return iso ?? '—';
  const base = `${MONTH_SHORT[parts.m - 1]} ${parts.d}`;
  return opts?.includeYear ? `${base}, ${parts.y}` : base;
}

export function describeBillSchedule(
  frequency: string,
  dueDay: number,
  anchorDate?: string | null
): string {
  const freq = normalizeFrequency(frequency);
  const parts = parseIsoParts(anchorDate);
  const day = parts && freq !== 'monthly' ? parts.d : dueDay;

  if (freq === 'monthly') {
    return `Every month on the ${ordinal(dueDay)}`;
  }

  if (freq === 'quarterly') {
    if (!parts) return `Quarterly · ${ordinal(dueDay)} (set schedule date)`;
    const base = (parts.m - 1) % 3;
    const months = [0, 3, 6, 9].map((offset) => MONTH_SHORT[(base + offset) % 12]).join(', ');
    return `${months} · ${ordinal(day)}`;
  }

  if (freq === 'semiannual') {
    if (!parts) return `Every 6 months · ${ordinal(dueDay)} (set schedule date)`;
    const m1 = (parts.m - 1) % 6;
    const m2 = (m1 + 6) % 12;
    return `${MONTH_SHORT[m1]} & ${MONTH_SHORT[m2]} · ${ordinal(day)}`;
  }

  if (freq === 'annual') {
    if (!parts) return `Yearly · ${ordinal(dueDay)} (set schedule date)`;
    return `Every ${MONTH_SHORT[parts.m - 1]} ${day}`;
  }

  if (freq === 'biweekly' || freq === 'weekly') {
    if (!parts) {
      return freq === 'weekly' ? 'Every week (set anchor date)' : 'Every 2 weeks (set anchor date)';
    }
    const weekday = WEEKDAYS[new Date(parts.y, parts.m - 1, parts.d).getDay()];
    return freq === 'weekly' ? `Every ${weekday}` : `Every other ${weekday}`;
  }

  return `Day ${dueDay}`;
}

export function statusUrgencyRank(item: BillStatusItem): number {
  switch (item.status) {
    case 'overdue':
      return 0;
    case 'awaiting':
      return 1;
    case 'upcoming':
      return 2;
    case 'paid':
      return 3;
    case 'not_due':
      return item.cycle_paid ? 4 : 5;
    default:
      return 6;
  }
}
