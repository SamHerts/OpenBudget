-- Splits each mortgage payment in the ledger into principal, interest and escrow.
--
-- A payment (e.g. checking -$2,680.85 "Pennymac") is one ledger row, but only its
-- interest and escrow are spending: the principal part pays down the loan and counts as
-- Saved/Invested. The split comes from the mortgage statement that billed the payment
-- (its due date and amount due) and is derived data: services::mortgage_splits rebuilds
-- the whole table after imports, so nothing here is edited by hand.

CREATE TABLE IF NOT EXISTS mortgage_payment_splits (
    transaction_id TEXT PRIMARY KEY NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    mortgage_statement_id TEXT NOT NULL REFERENCES mortgage_statements(id) ON DELETE CASCADE,
    principal_cents INTEGER NOT NULL CHECK (principal_cents >= 0),
    interest_cents INTEGER NOT NULL CHECK (interest_cents >= 0),
    escrow_cents INTEGER NOT NULL CHECK (escrow_cents >= 0),
    -- due: the statement's "amount due" for the payment after it.
    -- ytd: the statement's year-to-date totals, when they cover exactly this one payment
    --      (the first payment of a year whose earlier statement was never imported).
    match_basis TEXT NOT NULL CHECK (match_basis IN ('due', 'ytd')),
    UNIQUE (mortgage_statement_id, match_basis)
);

-- A payment whose amount or account changes, or that becomes a transfer, no longer
-- matches its statement; the next rebuild decides again.
CREATE TRIGGER IF NOT EXISTS trg_transactions_change_drops_mortgage_split
AFTER UPDATE OF amount_cents, account_id, is_transfer ON transactions
WHEN NEW.amount_cents <> OLD.amount_cents
  OR NEW.account_id <> OLD.account_id
  OR NEW.is_transfer <> OLD.is_transfer
BEGIN
    DELETE FROM mortgage_payment_splits WHERE transaction_id = NEW.id;
END;

-- Editing a statement's amounts or dates invalidates the split it produced.
CREATE TRIGGER IF NOT EXISTS trg_mortgage_statement_change_drops_split
AFTER UPDATE OF statement_date, due_date, payment_due_cents, principal_due_cents,
    interest_due_cents, escrow_due_cents, ytd_principal_cents, ytd_interest_cents,
    ytd_escrow_cents ON mortgage_statements
BEGIN
    DELETE FROM mortgage_payment_splits WHERE mortgage_statement_id = NEW.id;
END;
