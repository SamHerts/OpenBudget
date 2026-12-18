-- Add per-category rollover configuration and per-month budget overrides
-- for the full-feature Budgets tab.

ALTER TABLE categories
    ADD COLUMN rollover_enabled INTEGER NOT NULL DEFAULT 0;

ALTER TABLE categories
    ADD COLUMN rollover_start_month TEXT;

ALTER TABLE categories
    ADD COLUMN rollover_carry_negative INTEGER NOT NULL DEFAULT 0;

ALTER TABLE categories
    ADD COLUMN rollover_cap_cents INTEGER;

CREATE TABLE IF NOT EXISTS budget_overrides (
    category_id TEXT NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    month TEXT NOT NULL, -- YYYY-MM
    budget_cents INTEGER NOT NULL CHECK (budget_cents >= 0),
    notes TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (category_id, month)
);

CREATE INDEX IF NOT EXISTS idx_budget_overrides_month ON budget_overrides(month);
