-- Widen recurring_bills.frequency CHECK constraint to include 'semiannual' (every 6 months).
-- Executed with foreign_keys = OFF on the migration connection (SQLite 12-step table rebuild).

CREATE TABLE recurring_bills_new (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    vendor_pattern TEXT NOT NULL DEFAULT '',
    category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
    account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    expected_amount_cents INTEGER NOT NULL,
    frequency TEXT NOT NULL DEFAULT 'monthly' CHECK (
        frequency IN ('weekly', 'biweekly', 'monthly', 'quarterly', 'semiannual', 'annual')
    ),
    due_day INTEGER NOT NULL DEFAULT 1 CHECK (due_day BETWEEN 1 AND 31),
    autopay INTEGER NOT NULL DEFAULT 1,
    is_active INTEGER NOT NULL DEFAULT 1,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    offset_cents INTEGER NOT NULL DEFAULT 0,
    offset_pattern TEXT NOT NULL DEFAULT '',
    offset_label TEXT NOT NULL DEFAULT '',
    anchor_date TEXT
);

INSERT INTO recurring_bills_new (
    id, name, vendor_pattern, category_id, account_id,
    expected_amount_cents, frequency, due_day, autopay, is_active,
    notes, created_at, updated_at,
    offset_cents, offset_pattern, offset_label, anchor_date
)
SELECT
    id, name, vendor_pattern, category_id, account_id,
    expected_amount_cents, frequency, due_day, autopay, is_active,
    notes, created_at, updated_at,
    offset_cents, offset_pattern, offset_label, anchor_date
FROM recurring_bills;

DROP TABLE recurring_bills;
ALTER TABLE recurring_bills_new RENAME TO recurring_bills;
