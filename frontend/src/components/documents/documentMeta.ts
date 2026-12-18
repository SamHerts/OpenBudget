import { formatMoney } from '../../lib/format';
import type { DocumentVaultItem, ParsedDocument } from '../../lib/types';

export const KIND_LABELS: Record<string, string> = {
  statement: 'Bank / Card Statement',
  balance_statement: 'Balance Snapshot',
  mortgage: 'Mortgage Statement',
  paystub: 'Paystub',
  bill: 'Recurring Bill',
  w2: 'W-2 Form',
  tax_return: 'Form 1040 Return',
  unknown: 'Other / Unclassified',
};

export const KIND_BADGE_CLASSES: Record<string, string> = {
  statement: 'bg-indigo-500/15 text-indigo-400',
  balance_statement: 'bg-sky-500/15 text-sky-400',
  mortgage: 'bg-amber-500/15 text-amber-400',
  paystub: 'bg-emerald-500/15 text-emerald-400',
  bill: 'bg-violet-500/15 text-violet-400',
  w2: 'bg-cyan-500/15 text-cyan-400',
  tax_return: 'bg-teal-500/15 text-teal-400',
  unknown: 'bg-slate-500/15 text-slate-400',
};

export function kindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? kind.replace(/_/g, ' ');
}

export function kindBadgeClass(kind: string): string {
  return KIND_BADGE_CLASSES[kind] ?? KIND_BADGE_CLASSES.unknown;
}

const STATUS_LABELS: Record<string, string> = {
  staged: 'Needs review',
  error: 'Parse error',
  committed: 'Committed',
  discarded: 'Discarded',
};

const STATUS_BADGE_CLASSES: Record<string, string> = {
  staged: 'bg-indigo-500/15 text-indigo-400',
  error: 'bg-rose-500/15 text-rose-400',
  committed: 'bg-emerald-500/15 text-emerald-500',
  discarded: 'bg-slate-500/15 text-slate-400',
};

export function statusLabel(status: string): string {
  return STATUS_LABELS[status] ?? status;
}

export function statusBadgeClass(status: string): string {
  return STATUS_BADGE_CLASSES[status] ?? STATUS_BADGE_CLASSES.discarded;
}

export function needsReview(status: string): boolean {
  return status === 'staged' || status === 'error';
}

export function isPdf(mime: string): boolean {
  return mime === 'application/pdf';
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function plural(n: number, word: string, pluralWord = `${word}s`): string {
  return `${n} ${n === 1 ? word : pluralWord}`;
}

export function parsePayload(json: string | null | undefined): ParsedDocument | null {
  if (!json) return null;
  try {
    return JSON.parse(json) as ParsedDocument;
  } catch {
    return null;
  }
}

type LinkedCounts = Pick<
  DocumentVaultItem,
  | 'transaction_count'
  | 'balance_snapshot_count'
  | 'paystub_count'
  | 'bill_payment_count'
  | 'mortgage_statement_count'
  | 'investment_statement_count'
  | 'w2_count'
  | 'tax_return_count'
>;

/** Linked ledger records as `[count, singular noun, short noun]`, in display order. */
function linkedEntries(item: LinkedCounts): [number, string, string][] {
  return [
    [item.transaction_count, 'transaction', 'txns'],
    [item.mortgage_statement_count, 'mortgage statement', 'mortgage'],
    [item.investment_statement_count ?? 0, 'investment statement', 'investment'],
    [item.paystub_count, 'paystub', 'paystub'],
    [item.w2_count, 'W-2', 'W-2'],
    [item.tax_return_count, 'tax return', '1040'],
    [item.bill_payment_count, 'bill payment', 'bill'],
    [item.balance_snapshot_count, 'balance snapshot', 'balance'],
  ];
}

export function totalLinkedCount(item: LinkedCounts): number {
  return linkedEntries(item).reduce((sum, [n]) => sum + n, 0);
}

/** Long form, e.g. "12 transactions", for confirmations. */
export function linkedRecordParts(item: LinkedCounts): string[] {
  return linkedEntries(item)
    .filter(([n]) => n > 0)
    .map(([n, noun]) => plural(n, noun));
}

/** Short form, e.g. "12 txns", for table badges. */
export function linkedRecordBadges(item: LinkedCounts): string[] {
  return linkedEntries(item)
    .filter(([n]) => n > 0)
    .map(([n, , short]) => `${n} ${short}`);
}

/** One-line description of what the parser extracted from a staged document. */
export function summarizePayload(parsed: ParsedDocument | null): string | null {
  if (!parsed) return null;
  const bits: string[] = [];
  if (parsed.mortgage) {
    bits.push(`UPB ${formatMoney(parsed.mortgage.unpaid_principal_cents)}`);
    if (parsed.mortgage.interest_rate_millipct > 0) {
      bits.push(`${(parsed.mortgage.interest_rate_millipct / 1000).toFixed(3)}%`);
    }
    if (parsed.mortgage.payment_due_cents > 0) {
      bits.push(`Pmt ${formatMoney(parsed.mortgage.payment_due_cents)}`);
    }
  } else if (parsed.w2) {
    bits.push(`${parsed.w2.tax_year} W-2 • Wages ${formatMoney(parsed.w2.box1_wages_cents)}`);
  } else if (parsed.tax_return) {
    bits.push(
      `${parsed.tax_return.tax_year} 1040 • AGI ${formatMoney(parsed.tax_return.agi_cents)}`
    );
  } else if (parsed.paystub) {
    bits.push(
      `Gross ${formatMoney(parsed.paystub.gross_pay_cents)} → Net ${formatMoney(parsed.paystub.net_pay_cents)}`
    );
  } else if (parsed.bill) {
    bits.push(`Due ${formatMoney(parsed.bill.amount_due_cents)}`);
  } else {
    if (parsed.transactions.length > 0) bits.push(plural(parsed.transactions.length, 'txn'));
    if (parsed.ending_balance_cents !== null && parsed.ending_balance_cents !== undefined) {
      bits.push(`Bal ${formatMoney(parsed.ending_balance_cents)}`);
    }
  }
  return bits.length > 0 ? bits.join(' • ') : null;
}
