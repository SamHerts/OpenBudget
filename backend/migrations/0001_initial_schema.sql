-- HomeBudget Initial Schema (SQLite, WAL mode, integer cents for all monetary amounts)

PRAGMA foreign_keys = ON;

-- 1. Users & Authentication
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY NOT NULL,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    display_name TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);

CREATE TABLE IF NOT EXISTS api_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    token_prefix TEXT NOT NULL,
    scopes TEXT NOT NULL DEFAULT 'home_assistant:read',
    last_used_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 2. Application Key-Value Settings (e.g., optional Gemini settings, preferences)
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 3. Accounts (designed with external provider columns ready for future bank sync)
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    institution TEXT NOT NULL DEFAULT '',
    account_type TEXT NOT NULL CHECK (
        account_type IN (
            'checking', 'savings', 'credit_card', 'investment',
            'retirement', 'hsa', 'asset', 'loan', 'mortgage'
        )
    ),
    -- 'asset' or 'liability' for clean Net Worth classification
    account_class TEXT NOT NULL CHECK (account_class IN ('asset', 'liability')),
    last_four TEXT,
    currency TEXT NOT NULL DEFAULT 'USD',
    current_balance_cents INTEGER NOT NULL DEFAULT 0,
    balance_updated_at TEXT,
    include_in_net_worth INTEGER NOT NULL DEFAULT 1,
    is_archived INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    -- Extensibility for future SimpleFIN / Plaid / Teller sync
    provider_type TEXT NOT NULL DEFAULT 'manual',
    external_account_id TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_accounts_type ON accounts(account_type);
CREATE INDEX IF NOT EXISTS idx_accounts_external ON accounts(provider_type, external_account_id);

-- 4. Categories & Monthly Budgets
CREATE TABLE IF NOT EXISTS categories (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL DEFAULT 'expense' CHECK (kind IN ('expense', 'income', 'transfer', 'savings')),
    color TEXT NOT NULL DEFAULT '#6366f1',
    icon TEXT NOT NULL DEFAULT 'tag',
    monthly_budget_cents INTEGER, -- nullable if no budget target set
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_system INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 5. Parser Profiles (custom saved CSV column mappings & PDF regex templates)
CREATE TABLE IF NOT EXISTS parser_profiles (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    format TEXT NOT NULL CHECK (format IN ('csv', 'pdf_statement', 'pdf_paystub', 'pdf_bill')),
    institution TEXT NOT NULL DEFAULT '',
    default_account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    config_json TEXT NOT NULL,
    is_builtin INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 6. Archived Documents & Staging Inbox
CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY NOT NULL,
    original_filename TEXT NOT NULL,
    stored_path TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    file_size_bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL UNIQUE,
    source TEXT NOT NULL DEFAULT 'upload', -- upload, watched_folder
    document_kind TEXT NOT NULL DEFAULT 'unknown' CHECK (
        document_kind IN ('statement', 'paystub', 'bill', 'balance_statement', 'unknown')
    ),
    parser_used TEXT NOT NULL DEFAULT 'none',
    account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'staged' CHECK (
        status IN ('staged', 'committed', 'error', 'discarded')
    ),
    extracted_text TEXT,
    staged_payload_json TEXT, -- JSON of ParsedDocument editable before commit
    warnings_json TEXT NOT NULL DEFAULT '[]',
    error_message TEXT,
    statement_date TEXT,
    committed_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_documents_status ON documents(status);
CREATE INDEX IF NOT EXISTS idx_documents_created ON documents(created_at DESC);

-- 7. Historical Account Balance Snapshots (powers Net Worth over time)
CREATE TABLE IF NOT EXISTS balance_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    snapshot_date TEXT NOT NULL, -- YYYY-MM-DD
    balance_cents INTEGER NOT NULL,
    source TEXT NOT NULL DEFAULT 'manual', -- manual, document, check_in, sync
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(account_id, snapshot_date)
);
CREATE INDEX IF NOT EXISTS idx_balance_snapshots_date ON balance_snapshots(snapshot_date);

-- 8. Recurring Bills & Subscriptions
CREATE TABLE IF NOT EXISTS recurring_bills (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    vendor_pattern TEXT NOT NULL DEFAULT '',
    category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
    account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    expected_amount_cents INTEGER NOT NULL,
    frequency TEXT NOT NULL DEFAULT 'monthly' CHECK (
        frequency IN ('weekly', 'biweekly', 'monthly', 'quarterly', 'annual')
    ),
    due_day INTEGER NOT NULL DEFAULT 1 CHECK (due_day BETWEEN 1 AND 31),
    autopay INTEGER NOT NULL DEFAULT 1,
    is_active INTEGER NOT NULL DEFAULT 1,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 9. Transactions Ledger (amount_cents: negative = outflow/expense, positive = inflow/income)
CREATE TABLE IF NOT EXISTS transactions (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    tx_date TEXT NOT NULL, -- YYYY-MM-DD
    post_date TEXT,
    merchant TEXT NOT NULL,
    raw_description TEXT NOT NULL DEFAULT '',
    amount_cents INTEGER NOT NULL,
    category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
    is_transfer INTEGER NOT NULL DEFAULT 0,
    transfer_pair_id TEXT,
    is_pending INTEGER NOT NULL DEFAULT 0,
    is_excluded INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    tags_json TEXT NOT NULL DEFAULT '[]',
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    bill_id TEXT REFERENCES recurring_bills(id) ON DELETE SET NULL,
    dedup_hash TEXT,
    external_tx_id TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(tx_date DESC);
CREATE INDEX IF NOT EXISTS idx_transactions_account_date ON transactions(account_id, tx_date DESC);
CREATE INDEX IF NOT EXISTS idx_transactions_category ON transactions(category_id);
CREATE INDEX IF NOT EXISTS idx_transactions_dedup ON transactions(account_id, dedup_hash);
CREATE INDEX IF NOT EXISTS idx_transactions_external ON transactions(account_id, external_tx_id);

-- 10. Deterministic Categorization & Transfer Rules
CREATE TABLE IF NOT EXISTS categorization_rules (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 100,
    match_field TEXT NOT NULL DEFAULT 'description' CHECK (match_field IN ('description', 'merchant', 'any')),
    match_type TEXT NOT NULL DEFAULT 'contains' CHECK (match_type IN ('contains', 'starts_with', 'exact', 'regex')),
    match_pattern TEXT NOT NULL,
    account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    min_amount_cents INTEGER,
    max_amount_cents INTEGER,
    set_category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
    set_merchant TEXT,
    set_is_transfer INTEGER, -- nullable: 0/1 to override
    set_tags_json TEXT,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_rules_priority ON categorization_rules(priority ASC);

-- 11. Paystubs (First-class Gross -> Taxes / Deductions / Retirement -> Net tracking)
CREATE TABLE IF NOT EXISTS paystubs (
    id TEXT PRIMARY KEY NOT NULL,
    pay_date TEXT NOT NULL, -- YYYY-MM-DD
    period_start TEXT,
    period_end TEXT,
    employer TEXT NOT NULL,
    gross_pay_cents INTEGER NOT NULL DEFAULT 0,
    net_pay_cents INTEGER NOT NULL DEFAULT 0,
    federal_tax_cents INTEGER NOT NULL DEFAULT 0,
    state_tax_cents INTEGER NOT NULL DEFAULT 0,
    fica_tax_cents INTEGER NOT NULL DEFAULT 0,
    medicare_tax_cents INTEGER NOT NULL DEFAULT 0,
    retirement_401k_cents INTEGER NOT NULL DEFAULT 0,
    hsa_cents INTEGER NOT NULL DEFAULT 0,
    health_insurance_cents INTEGER NOT NULL DEFAULT 0,
    other_pretax_cents INTEGER NOT NULL DEFAULT 0,
    post_tax_deductions_cents INTEGER NOT NULL DEFAULT 0,
    employer_match_cents INTEGER NOT NULL DEFAULT 0,
    line_items_json TEXT NOT NULL DEFAULT '[]',
    deposit_account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    retirement_account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    hsa_account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_paystubs_date ON paystubs(pay_date DESC);

-- 12. Bill Payments History
CREATE TABLE IF NOT EXISTS bill_payments (
    id TEXT PRIMARY KEY NOT NULL,
    bill_id TEXT NOT NULL REFERENCES recurring_bills(id) ON DELETE CASCADE,
    billing_month TEXT NOT NULL, -- YYYY-MM
    due_date TEXT NOT NULL,
    paid_date TEXT,
    amount_cents INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'upcoming' CHECK (status IN ('upcoming', 'paid', 'overdue')),
    transaction_id TEXT REFERENCES transactions(id) ON DELETE SET NULL,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(bill_id, billing_month)
);
CREATE INDEX IF NOT EXISTS idx_bill_payments_month ON bill_payments(billing_month);
