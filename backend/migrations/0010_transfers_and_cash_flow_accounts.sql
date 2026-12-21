-- First-class transfers between accounts, plus a per-account cash-flow switch.
--
-- A transfer is one movement of money from one account to another. Each side may
-- or may not have a ledger row: a balance-only account (e.g. an IRA known only from
-- statement snapshots) has no transaction for its leg, so from_tx_id / to_tx_id are
-- nullable. A transaction is at most one leg of one transfer (the outflow is always
-- the from leg and the inflow the to leg, so the UNIQUE columns cannot collide).

CREATE TABLE IF NOT EXISTS transfers (
    id TEXT PRIMARY KEY NOT NULL,
    from_account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    to_account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    amount_cents INTEGER NOT NULL CHECK (amount_cents > 0),
    transfer_date TEXT NOT NULL, -- YYYY-MM-DD (date of the outflow leg when known)
    kind TEXT NOT NULL CHECK (
        -- borrowing: loan proceeds moving into an account, e.g. a margin loan or a
        -- line of credit drawn into cash. Not income, and not a withdrawal of savings.
        kind IN ('internal', 'card_payment', 'loan_payment', 'contribution', 'withdrawal', 'borrowing')
    ),
    -- Deleting a leg (e.g. deleting its source document) removes the link; the matcher
    -- re-links it when the document is imported again.
    from_tx_id TEXT UNIQUE REFERENCES transactions(id) ON DELETE CASCADE,
    to_tx_id TEXT UNIQUE REFERENCES transactions(id) ON DELETE CASCADE,
    match_source TEXT NOT NULL DEFAULT 'auto' CHECK (match_source IN ('auto', 'manual')),
    -- 1 when linking is what marked that leg as a transfer (it was counted as income or
    -- spending before); unlinking clears its transfer flag again.
    from_promoted INTEGER NOT NULL DEFAULT 0,
    to_promoted INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    CHECK (from_account_id <> to_account_id),
    CHECK (from_tx_id IS NOT NULL OR to_tx_id IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS idx_transfers_from_account ON transfers(from_account_id, transfer_date);
CREATE INDEX IF NOT EXISTS idx_transfers_to_account ON transfers(to_account_id, transfer_date);

-- Pairs the user unlinked, so automatic matching never re-creates them.
CREATE TABLE IF NOT EXISTS transfer_dismissals (
    from_tx_id TEXT NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    to_tx_id TEXT NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (from_tx_id, to_tx_id)
);

-- A transaction that stops being a transfer (manual edit, bulk edit, or a rule re-run)
-- can no longer be a transfer leg.
CREATE TRIGGER IF NOT EXISTS trg_transactions_untransfer_unlinks
AFTER UPDATE OF is_transfer ON transactions
WHEN NEW.is_transfer = 0 AND OLD.is_transfer <> 0
BEGIN
    DELETE FROM transfers WHERE from_tx_id = NEW.id OR to_tx_id = NEW.id;
END;

-- Legs must stay equal and opposite: changing a leg's amount or account drops the link.
CREATE TRIGGER IF NOT EXISTS trg_transactions_amount_change_unlinks
AFTER UPDATE OF amount_cents, account_id ON transactions
WHEN NEW.amount_cents <> OLD.amount_cents OR NEW.account_id <> OLD.account_id
BEGIN
    DELETE FROM transfers WHERE from_tx_id = NEW.id OR to_tx_id = NEW.id;
END;

-- An account's own income and spending count toward household cash flow (Overview,
-- budgets) only when this is on. Investment and retirement accounts default to off:
-- their activity (dividends, trades) is not household income or spending, and money
-- moving in or out of them is tracked as transfers instead.
ALTER TABLE accounts
    ADD COLUMN include_in_cash_flow INTEGER NOT NULL DEFAULT 1;

UPDATE accounts
SET include_in_cash_flow = 0
WHERE account_type IN ('investment', 'retirement', 'hsa');
