-- HomeBudget Migration 0005: Investments & Retirement Statements, Holdings, and Projection Settings

-- 1. Investment & Retirement Statements (period performance, cashflows, contributions, match, dividends, vested)
CREATE TABLE IF NOT EXISTS investment_statements (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    statement_date TEXT NOT NULL, -- YYYY-MM-DD (period end date)
    period_start TEXT,            -- optional YYYY-MM-DD
    beginning_balance_cents INTEGER NOT NULL DEFAULT 0,
    ending_balance_cents INTEGER NOT NULL DEFAULT 0,
    cash_balance_cents INTEGER NOT NULL DEFAULT 0,
    securities_value_cents INTEGER NOT NULL DEFAULT 0,
    employee_contributions_cents INTEGER NOT NULL DEFAULT 0,
    employer_contributions_cents INTEGER NOT NULL DEFAULT 0,
    ytd_employee_contributions_cents INTEGER NOT NULL DEFAULT 0,
    ytd_employer_contributions_cents INTEGER NOT NULL DEFAULT 0,
    dividends_cents INTEGER NOT NULL DEFAULT 0,
    ytd_dividends_cents INTEGER NOT NULL DEFAULT 0,
    fees_cents INTEGER NOT NULL DEFAULT 0,
    net_transfers_cents INTEGER NOT NULL DEFAULT 0,
    gain_loss_cents INTEGER NOT NULL DEFAULT 0,
    ytd_gain_loss_cents INTEGER NOT NULL DEFAULT 0,
    vested_balance_cents INTEGER,
    prior_year_end_value_cents INTEGER,
    estimated_annual_income_cents INTEGER NOT NULL DEFAULT 0,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(account_id, statement_date)
);
CREATE INDEX IF NOT EXISTS idx_investment_statements_acct_date
    ON investment_statements(account_id, statement_date DESC);
CREATE INDEX IF NOT EXISTS idx_investment_statements_doc
    ON investment_statements(document_id);

-- 2. Investment Holdings (positions per statement or manually tracked)
CREATE TABLE IF NOT EXISTS investment_holdings (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    statement_id TEXT REFERENCES investment_statements(id) ON DELETE CASCADE,
    as_of_date TEXT NOT NULL, -- YYYY-MM-DD
    symbol TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    asset_class TEXT NOT NULL DEFAULT 'us_equity' CHECK (
        asset_class IN ('us_equity', 'intl_equity', 'fixed_income', 'real_estate', 'commodities', 'cash', 'other')
    ),
    quantity REAL NOT NULL DEFAULT 0.0,
    price_cents INTEGER NOT NULL DEFAULT 0,
    market_value_cents INTEGER NOT NULL DEFAULT 0,
    cost_basis_cents INTEGER,
    unrealized_gain_cents INTEGER,
    prior_market_value_cents INTEGER,
    est_annual_income_cents INTEGER,
    yield_bps INTEGER,
    weight_bps INTEGER,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_investment_holdings_acct_date
    ON investment_holdings(account_id, as_of_date DESC);
CREATE INDEX IF NOT EXISTS idx_investment_holdings_stmt
    ON investment_holdings(statement_id);
CREATE INDEX IF NOT EXISTS idx_investment_holdings_symbol
    ON investment_holdings(symbol);

-- 3. Saved Investment & Retirement Projection Profile (all *_bps fields: 100 bps = 1.00%)
CREATE TABLE IF NOT EXISTS investment_projection_settings (
    id TEXT PRIMARY KEY NOT NULL,
    current_age INTEGER NOT NULL DEFAULT 32,
    retirement_age INTEGER NOT NULL DEFAULT 65,
    annual_salary_cents INTEGER NOT NULL DEFAULT 0,
    salary_growth_bps INTEGER NOT NULL DEFAULT 300,
    expected_return_bps INTEGER NOT NULL DEFAULT 750,
    inflation_bps INTEGER NOT NULL DEFAULT 250,
    safe_withdrawal_bps INTEGER NOT NULL DEFAULT 400,
    employee_401k_mode TEXT NOT NULL DEFAULT 'percent' CHECK (employee_401k_mode IN ('percent', 'fixed_monthly')),
    employee_401k_bps INTEGER NOT NULL DEFAULT 300,
    employee_401k_monthly_cents INTEGER NOT NULL DEFAULT 0,
    employer_match_mode TEXT NOT NULL DEFAULT 'formula' CHECK (employer_match_mode IN ('formula', 'fixed_monthly')),
    employer_match_rate_bps INTEGER NOT NULL DEFAULT 5000,
    employer_match_cap_bps INTEGER NOT NULL DEFAULT 600,
    employer_base_bps INTEGER NOT NULL DEFAULT 0,
    employer_match_monthly_cents INTEGER NOT NULL DEFAULT 0,
    ira_monthly_cents INTEGER NOT NULL DEFAULT 0,
    brokerage_monthly_cents INTEGER NOT NULL DEFAULT 0,
    hsa_monthly_cents INTEGER NOT NULL DEFAULT 0,
    extra_monthly_cents INTEGER NOT NULL DEFAULT 0,
    annual_lump_sum_cents INTEGER NOT NULL DEFAULT 0,
    enforce_irs_401k_cap INTEGER NOT NULL DEFAULT 1,
    included_account_ids_json TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
