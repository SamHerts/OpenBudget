import { useEffect, useState } from 'react';
import { Link2, Unlink } from 'lucide-react';
import { Modal } from '../Modal';
import { api } from '../../lib/api';
import { formatMoney } from '../../lib/format';
import type {
  Account,
  TransactionExpanded,
  TransferCandidate,
  TransferKind,
} from '../../lib/types';

export const TRANSFER_KIND_LABELS: Record<TransferKind, string> = {
  internal: 'Internal transfer',
  card_payment: 'Card payment',
  loan_payment: 'Loan payment',
  contribution: 'Contribution',
  withdrawal: 'Withdrawal',
  borrowing: 'Borrowing (loan draw)',
};

interface TransferLinkModalProps {
  tx: TransactionExpanded | null;
  accounts: Account[];
  onClose: () => void;
  /** Called after a link or unlink so the caller can reload. */
  onChanged: () => Promise<void> | void;
}

/**
 * Shows a transaction's transfer link, or lets the user link it to the other leg (a
 * matching transaction in another account) or to an account that has no ledger rows.
 */
export function TransferLinkModal({ tx, accounts, onClose, onChanged }: TransferLinkModalProps) {
  const [candidates, setCandidates] = useState<TransferCandidate[] | null>(null);
  const [counterpartyId, setCounterpartyId] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const linked = !!tx?.transfer_id;

  useEffect(() => {
    setCandidates(null);
    setCounterpartyId('');
    setError(null);
    if (!tx || tx.transfer_id) return;
    let cancelled = false;
    api
      .transferCandidates(tx.id)
      .then((list) => {
        if (!cancelled) setCandidates(list);
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Failed loading matches');
      });
    return () => {
      cancelled = true;
    };
  }, [tx]);

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
      await onChanged();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed updating transfer');
    } finally {
      setBusy(false);
    }
  };

  const outflow = (tx?.amount_cents ?? 0) < 0;
  const otherAccounts = accounts.filter((a) => a.id !== tx?.account_id && !a.is_archived);

  return (
    <Modal
      open={!!tx}
      onClose={onClose}
      title={linked ? 'Transfer details' : 'Link transfer'}
      subtitle={
        tx
          ? `${tx.tx_date} · ${tx.merchant} · ${formatMoney(tx.amount_cents, { showSign: true })} · ${tx.account_name}`
          : undefined
      }
    >
      {tx && linked && (
        <div className="space-y-4 text-xs">
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2">
            <dt className="text-slate-500">Type</dt>
            <dd>
              <select
                aria-label="Transfer type"
                value={tx.transfer_kind ?? 'internal'}
                disabled={busy}
                onChange={(e) =>
                  void run(() =>
                    api.setTransferKind(tx.transfer_id as string, e.target.value as TransferKind),
                  )
                }
                className="rounded-lg border border-slate-300 bg-white px-2 py-1 font-medium dark:border-slate-700 dark:bg-slate-900"
              >
                {(Object.keys(TRANSFER_KIND_LABELS) as TransferKind[]).map((k) => (
                  <option key={k} value={k}>
                    {TRANSFER_KIND_LABELS[k]}
                  </option>
                ))}
              </select>
            </dd>
            <dt className="text-slate-500">{outflow ? 'To' : 'From'}</dt>
            <dd className="font-medium">{tx.transfer_counterparty_account_name}</dd>
            <dt className="text-slate-500">Other side</dt>
            <dd>
              {tx.transfer_counterpart_tx_id
                ? 'Matched to a transaction in that account'
                : 'That account has no transaction for this transfer'}
            </dd>
          </dl>
          <p className="text-slate-500">
            Unlinking keeps a transaction that was already a transfer marked as one; a transaction
            that linking marked as a transfer counts as income or spending again. Automatic matching
            will not pair these two again.
          </p>
          <button
            type="button"
            disabled={busy}
            onClick={() => void run(() => api.unlinkTransfer(tx.transfer_id as string))}
            className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/40 px-3 py-1.5 font-semibold text-rose-500 hover:bg-rose-500/10 disabled:opacity-50"
          >
            <Unlink className="h-3.5 w-3.5" />
            Unlink
          </button>
        </div>
      )}

      {tx && !linked && (
        <div className="space-y-5 text-xs">
          <section>
            <h3 className="mb-2 font-semibold">
              Matching {outflow ? 'deposits' : 'withdrawals'} in other accounts
            </h3>
            {candidates === null && !error && <p className="text-slate-500">Looking…</p>}
            {candidates && candidates.length === 0 && (
              <p className="text-slate-500">
                No transaction of {formatMoney(Math.abs(tx.amount_cents))} within 10 days in another
                account.
              </p>
            )}
            {candidates && candidates.length > 0 && (
              <ul className="divide-y divide-slate-200 rounded-lg border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
                {candidates.map((c) => (
                  <li key={c.id} className="flex items-center justify-between gap-3 px-3 py-2">
                    <div className="min-w-0">
                      <div className="truncate font-medium">{c.merchant}</div>
                      <div className="text-[11px] text-slate-500">
                        {c.tx_date} · {c.account_name} ·{' '}
                        {c.day_distance === 0
                          ? 'same day'
                          : `${c.day_distance} day${c.day_distance === 1 ? '' : 's'} apart`}
                      </div>
                    </div>
                    <span className="font-mono-num whitespace-nowrap">
                      {formatMoney(c.amount_cents, { showSign: true })}
                    </span>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() =>
                        void run(() => api.linkTransfer({ tx_id: tx.id, other_tx_id: c.id }))
                      }
                      className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-2.5 py-1 font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
                    >
                      <Link2 className="h-3.5 w-3.5" />
                      Link
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section>
            <h3 className="mb-1 font-semibold">
              Or {outflow ? 'to' : 'from'} an account with no transactions
            </h3>
            <p className="mb-2 text-slate-500">
              For accounts tracked only by statement balances, such as an IRA or brokerage.
            </p>
            <div className="flex gap-2">
              <select
                value={counterpartyId}
                onChange={(e) => setCounterpartyId(e.target.value)}
                aria-label="Other account"
                className="flex-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
              >
                <option value="">Choose an account…</option>
                {otherAccounts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name}
                    {a.institution ? ` (${a.institution})` : ''}
                  </option>
                ))}
              </select>
              <button
                type="button"
                disabled={busy || !counterpartyId}
                onClick={() =>
                  void run(() =>
                    api.linkTransfer({
                      tx_id: tx.id,
                      counterparty_account_id: counterpartyId,
                    }),
                  )
                }
                className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1.5 font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                <Link2 className="h-3.5 w-3.5" />
                Link
              </button>
            </div>
          </section>
          <p className="text-slate-500">
            Linking marks both sides as a transfer, so they no longer count as income or spending.
          </p>
        </div>
      )}

      {error && (
        <div className="mt-4 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-400">
          {error}
        </div>
      )}
    </Modal>
  );
}
