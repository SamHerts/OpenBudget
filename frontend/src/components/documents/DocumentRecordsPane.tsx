import type { ComponentType, ReactNode } from 'react';
import {
  ArrowLeftRight,
  CalendarClock,
  FileSpreadsheet,
  Home,
  Landmark,
  RotateCcw,
  TrendingUp,
} from 'lucide-react';
import type {
  Account,
  DocumentVaultItem,
  PageKey,
  TransactionsFilterIntent,
} from '../../lib/types';
import { formatBytes, plural, totalLinkedCount } from './documentMeta';

interface DocumentRecordsPaneProps {
  item: DocumentVaultItem;
  accounts: Account[];
  savingAccount: boolean;
  onChangeAccount: (accountId: string) => void;
  onReimport: () => void;
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
  onNavigate?: (page: PageKey) => void;
}

interface LinkButton {
  key: string;
  label: string;
  icon: ComponentType<{ className?: string }>;
  tone: string;
  onClick?: () => void;
}

/** Right-hand pane for processed documents: what the file produced, and its metadata. */
export function DocumentRecordsPane({
  item,
  accounts,
  savingAccount,
  onChangeAccount,
  onReimport,
  onOpenTransactions,
  onNavigate,
}: DocumentRecordsPaneProps) {
  const go = (page: PageKey) => (onNavigate ? () => onNavigate(page) : undefined);
  const w2AndReturns = [
    item.w2_count > 0 ? plural(item.w2_count, 'W-2') : null,
    item.tax_return_count > 0 ? plural(item.tax_return_count, '1040') : null,
  ]
    .filter(Boolean)
    .join(' • ');

  const candidates: (LinkButton | false | '')[] = [
    item.transaction_count > 0 && {
      key: 'tx',
      label: plural(item.transaction_count, 'transaction'),
      icon: ArrowLeftRight,
      tone: 'border-indigo-500/30 bg-indigo-500/10 text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300',
      onClick: onOpenTransactions
        ? () =>
            onOpenTransactions({
              documentId: item.id,
              includeTransfers: true,
              includeExcluded: true,
              contextTitle: `Source: ${item.original_filename}`,
              contextSubtitle: `${plural(item.transaction_count, 'imported transaction')}`,
              returnTo: 'documents',
              returnLabel: 'Back to Documents',
            })
        : undefined,
    },
    item.mortgage_statement_count > 0 && {
      key: 'mortgage',
      label: plural(item.mortgage_statement_count, 'mortgage statement'),
      icon: Home,
      tone: 'border-amber-500/30 bg-amber-500/10 text-amber-500 hover:bg-amber-500/20 dark:text-amber-300',
      onClick: go('mortgage'),
    },
    (item.investment_statement_count ?? 0) > 0 && {
      key: 'investments',
      label: plural(item.investment_statement_count ?? 0, 'investment statement'),
      icon: TrendingUp,
      tone: 'border-indigo-500/30 bg-indigo-500/10 text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-300',
      onClick: go('investments'),
    },
    item.paystub_count > 0 && {
      key: 'paystubs',
      label: plural(item.paystub_count, 'paystub'),
      icon: FileSpreadsheet,
      tone: 'border-emerald-500/30 bg-emerald-500/10 text-emerald-500 hover:bg-emerald-500/20 dark:text-emerald-300',
      onClick: go('paystubs'),
    },
    w2AndReturns && {
      key: 'taxes',
      label: w2AndReturns,
      icon: Landmark,
      tone: 'border-cyan-500/30 bg-cyan-500/10 text-cyan-500 hover:bg-cyan-500/20 dark:text-cyan-300',
      onClick: go('taxes'),
    },
    item.bill_payment_count > 0 && {
      key: 'bills',
      label: plural(item.bill_payment_count, 'bill payment'),
      icon: CalendarClock,
      tone: 'border-violet-500/30 bg-violet-500/10 text-violet-500 hover:bg-violet-500/20 dark:text-violet-300',
      onClick: go('bills'),
    },
    item.balance_snapshot_count > 0 && {
      key: 'balance',
      label: plural(item.balance_snapshot_count, 'balance snapshot'),
      icon: TrendingUp,
      tone: 'border-sky-500/30 bg-sky-500/10 text-sky-500 hover:bg-sky-500/20 dark:text-sky-300',
      onClick: go('networth'),
    },
  ];
  const links = candidates.filter((l): l is LinkButton => Boolean(l));

  const rows: [string, ReactNode][] = [
    ['Type', <span className="font-mono text-[11px]">{item.mime_type}</span>],
    ['Size', <span className="font-mono-num">{formatBytes(item.file_size_bytes)}</span>],
    ['Source', <span className="capitalize">{item.source.replace(/_/g, ' ')}</span>],
    ['Parser', <span className="font-mono text-[11px]">{item.parser_used}</span>],
  ];
  if (item.statement_date) {
    rows.push(['Statement date', <span className="font-mono-num">{item.statement_date}</span>]);
  }
  rows.push(['Added', <span className="font-mono-num text-[11px]">{item.created_at}</span>]);
  if (item.committed_at) {
    rows.push(['Committed', <span className="font-mono-num text-[11px]">{item.committed_at}</span>]);
  }
  rows.push([
    'SHA-256',
    <span title={item.sha256} className="font-mono text-[11px] text-slate-400">
      {item.sha256.slice(0, 14)}…
    </span>,
  ]);

  return (
    <div className="flex min-w-0 flex-col gap-4 text-xs">
      <section className="rounded-xl border border-slate-200 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-950/70">
        <h3 className="mb-3 font-semibold uppercase tracking-wider text-slate-500">
          Records from this file
        </h3>
        {totalLinkedCount(item) === 0 ? (
          <p className="text-slate-500">
            {item.status === 'discarded'
              ? 'This file was discarded, so nothing was imported. Reimport it to review it again.'
              : 'No ledger records are linked to this file.'}
          </p>
        ) : (
          <div className="flex flex-wrap gap-2">
            {links.map(({ key, label, icon: Icon, tone, onClick }) => (
              <button
                key={key}
                type="button"
                disabled={!onClick}
                onClick={onClick}
                className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 font-semibold disabled:cursor-default ${tone}`}
              >
                <Icon className="h-3.5 w-3.5" />
                {label}
              </button>
            ))}
          </div>
        )}
      </section>

      <section className="rounded-xl border border-slate-200 bg-slate-50/70 p-4 dark:border-slate-800 dark:bg-slate-950/70">
        <h3 className="mb-3 font-semibold uppercase tracking-wider text-slate-500">File details</h3>
        <dl className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <dt className="shrink-0 text-slate-500">Account</dt>
            <dd className="min-w-0 flex-1 text-right">
              <select
                aria-label="Linked account"
                disabled={savingAccount}
                value={item.account_id ?? ''}
                onChange={(e) => onChangeAccount(e.target.value)}
                className="max-w-full rounded-lg border border-slate-300 bg-white px-2 py-1 text-right text-[11px] font-medium text-slate-900 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-100"
              >
                <option value="">None (unassigned)</option>
                {accounts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name}
                  </option>
                ))}
              </select>
            </dd>
          </div>
          {rows.map(([label, value]) => (
            <div key={label} className="flex justify-between gap-2">
              <dt className="text-slate-500">{label}</dt>
              <dd className="min-w-0 truncate text-right">{value}</dd>
            </div>
          ))}
        </dl>
      </section>

      <section className="rounded-xl border border-amber-500/25 bg-amber-500/5 p-4">
        <div className="flex items-start justify-between gap-3">
          <p className="text-slate-500">
            {item.status === 'discarded'
              ? 'Parse this file again and send it back to review.'
              : 'Made a mistake? Remove what this file imported and review it again.'}
          </p>
          <button
            type="button"
            onClick={onReimport}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-1.5 font-semibold text-amber-600 hover:bg-amber-500/20 dark:text-amber-400"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            Reimport
          </button>
        </div>
      </section>
    </div>
  );
}
