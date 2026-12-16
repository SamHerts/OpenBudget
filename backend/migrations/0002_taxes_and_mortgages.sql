-- HomeBudget Migration 0002: Mortgage Statements, W-2 Forms, and Form 1040 Tax Returns

-- 1. Mortgage Statements (CFPB Periodic Billing Statement fields)
CREATE TABLE IF NOT EXISTS mortgage_statements (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    statement_date TEXT NOT NULL, -- YYYY-MM-DD
    due_date TEXT,
    servicer TEXT NOT NULL,
    loan_number_last_four TEXT,
    unpaid_principal_cents INTEGER NOT NULL DEFAULT 0,
    escrow_balance_cents INTEGER NOT NULL DEFAULT 0,
    -- Interest rate in thousandths of a percent (e.g., 5.990% = 5990)
    interest_rate_millipct INTEGER NOT NULL DEFAULT 0,
    payment_due_cents INTEGER NOT NULL DEFAULT 0,
    principal_due_cents INTEGER NOT NULL DEFAULT 0,
    interest_due_cents INTEGER NOT NULL DEFAULT 0,
    escrow_due_cents INTEGER NOT NULL DEFAULT 0,
    ytd_principal_cents INTEGER NOT NULL DEFAULT 0,
    ytd_interest_cents INTEGER NOT NULL DEFAULT 0,
    ytd_escrow_cents INTEGER NOT NULL DEFAULT 0,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_mortgage_statements_date ON mortgage_statements(statement_date DESC);

-- 2. W-2 Wage and Tax Statements
CREATE TABLE IF NOT EXISTS w2_forms (
    id TEXT PRIMARY KEY NOT NULL,
    tax_year INTEGER NOT NULL,
    employer TEXT NOT NULL,
    employee_name TEXT NOT NULL DEFAULT '',
    box1_wages_cents INTEGER NOT NULL DEFAULT 0,
    box2_fed_tax_cents INTEGER NOT NULL DEFAULT 0,
    box3_ss_wages_cents INTEGER NOT NULL DEFAULT 0,
    box4_ss_tax_cents INTEGER NOT NULL DEFAULT 0,
    box5_medicare_wages_cents INTEGER NOT NULL DEFAULT 0,
    box6_medicare_tax_cents INTEGER NOT NULL DEFAULT 0,
    box12_401k_trad_cents INTEGER NOT NULL DEFAULT 0, -- Code D
    box12_401k_roth_cents INTEGER NOT NULL DEFAULT 0, -- Code AA
    box12_hsa_cents INTEGER NOT NULL DEFAULT 0,       -- Code W
    box12_health_cents INTEGER NOT NULL DEFAULT 0,    -- Code DD
    box16_state_wages_cents INTEGER NOT NULL DEFAULT 0,
    box17_state_tax_cents INTEGER NOT NULL DEFAULT 0,
    state_code TEXT NOT NULL DEFAULT '',
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_w2_forms_year ON w2_forms(tax_year DESC);

-- 3. Federal Form 1040 Tax Returns
CREATE TABLE IF NOT EXISTS tax_returns (
    id TEXT PRIMARY KEY NOT NULL,
    tax_year INTEGER NOT NULL UNIQUE,
    filing_status TEXT NOT NULL DEFAULT 'married_filing_jointly',
    total_income_cents INTEGER NOT NULL DEFAULT 0,     -- Line 9
    agi_cents INTEGER NOT NULL DEFAULT 0,              -- Line 11
    deduction_type TEXT NOT NULL DEFAULT 'standard',   -- standard | itemized
    deduction_cents INTEGER NOT NULL DEFAULT 0,        -- Line 12
    taxable_income_cents INTEGER NOT NULL DEFAULT 0,   -- Line 15
    total_tax_cents INTEGER NOT NULL DEFAULT 0,        -- Line 24
    total_payments_cents INTEGER NOT NULL DEFAULT 0,   -- Line 33
    refund_cents INTEGER NOT NULL DEFAULT 0,           -- Line 34
    amount_owed_cents INTEGER NOT NULL DEFAULT 0,      -- Line 37
    state_tax_cents INTEGER NOT NULL DEFAULT 0,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_tax_returns_year ON tax_returns(tax_year DESC);
