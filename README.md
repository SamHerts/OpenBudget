# HomeBudget

A bespoke, self-hosted personal finance, document ingestion, multi-timeframe spending, tax, and net worth dashboard built with **Rust (Axum + SQLite)** and **React + TypeScript + Tailwind CSS**, designed for single-container deployment (including Synology NAS / Docker).

---

## Table of Contents

- [Key Features](#key-features)
- [Tech Stack & Architecture](#tech-stack--architecture)
- [Repository Structure](#repository-structure)
- [Prerequisites](#prerequisites)
- [Getting Started (Local Development)](#getting-started-local-development)
- [First-Run Onboarding Walkthrough](#first-run-onboarding-walkthrough)
- [Configuration & Environment Variables](#configuration--environment-variables)
- [Data Storage, Security & Privacy](#data-storage-security--privacy)
- [API Overview](#api-overview)
- [Testing & Quality Checks](#testing--quality-checks)
- [Docker & Synology NAS Deployment](#docker--synology-nas-deployment)
- [Troubleshooting](#troubleshooting)

---

## Key Features

- **Zero Bank Logins Required (Extensible Later):** 100% local file ingestion today, with `provider_type`, `external_account_id`, and `external_tx_id` schema columns plus a `DataProvider` module ready for optional bank sync (e.g., SimpleFIN / Plaid) later.
- **Multi-Timeframe Interactive Overview:**
  - Switch between **1M**, **3M**, **6M**, **YTD** (with prior full-year stepping), **12M**, **All Time**, and **Custom** date ranges.
  - View period totals, monthly/daily averages, period-over-period comparisons, scaled category budgets, a **Cashflow / Net Worth** chart toggle, and a side-by-side **Timeframe Breakdown** comparison table.
  - Click any KPI card, category donut slice, budget bar, top merchant, or chart bar to drill directly into the matching filtered **Transactions** view (with preserved Overview timeframe state and one-click **← Back to Overview**).
- **Deterministic Document Ingestion & Staging Inbox:**
  - **CSV** with built-in institution presets (Chase, Amex, Capital One, Bank of America, Citi, Discover, Apple Card, generic header detector) and an interactive column mapper that saves reusable profiles to SQLite.
  - **OFX / QFX** (SGML + XML) with automatic `FITID` deduplication and ending-balance capture.
  - **PDF & Plain Text** via layout-preserving `pdftotext -layout` extraction plus customizable regex templates and descriptive filename hints (`institution`, account type, last four digits, statement period).
  - Supports **bank/credit card statements, balance statements, paystubs, monthly bills, mortgage statements, W-2 forms, and Form 1040 tax returns**.
  - **Two Intake Channels & One Documents Page:** Multi-file drag-and-drop in the web UI **or** drop files into the watched folder (`<DATA_DIR>/inbox`, ideal for an SMB share). Files are SHA-256 deduplicated, archived under `<DATA_DIR>/archive/YYYY/MM/`, reviewed side-by-side before committing, and kept on the **Documents** page (Needs review / Committed / Discarded / All) with preview/download, reimport, optional cascade deletion of linked ledger records, and transaction `Doc` / `No doc` provenance filtering (`has_document=false`).
- **Three-Tier Categorization & Rules:**
  - **Tier 1 — Deterministic Rules:** Priority-ordered `contains`, `starts_with`, `exact`, and `regex` rules with full create/edit/pause/delete UI, a built-in live pattern tester, and one-click retroactive execution across all transactions.
  - **Tier 2 — Learned Merchant Memory:** Store-number-aware normalization (e.g., `COSTCO GAS #2231` and `Costco Gas #0817` match each other without colliding with `Costco Whse`) that learns from your ledger history.
  - **Natural-Language Classification & Bulk Propagation:** Describe what a purchase was right on a transaction row to auto-bucket it; recategorizing a single transaction detects other matching transactions for that merchant and offers one-click **Apply to all matching** and **Apply & Save Rule**.
  - Categories, categorization rules and parser profiles are managed under **Settings** (tabs: General, Categories, Categorization Rules, Parser Profiles, Integrations & AI).
- **Monthly Budgets:**
  - The **Budgets** page shows one month at a time: spent vs. available per expense category, remaining, a pace marker for today on the current month (skipped for one-off bills with ≤2 charges), and a 12-month spend sparkline against the budget. Budgets are edited inline; unbudgeted and uncategorized spending is called out separately.
  - **Rollover:** per category, unspent budget carries into the next month from a chosen start month, optionally with a cap and optionally carrying overspending forward. The single-month Overview budgets include the carry.
  - **Suggest from history:** proposes budgets from completed months (lookback, median/average, rounding, cushion) and applies the ones you tick.
- **Net Worth, Investments, Mortgages, Paystubs, Taxes & Recurring Bills:**
  - **Linked Transfers:** Money moving between your own accounts is one transfer record (internal, card payment, loan payment, contribution, or withdrawal). Matching withdrawals and deposits are paired automatically on import (exact amount, within 5 days, only when unambiguous), and any transfer can be linked by hand to its other side, or to an account tracked only by statement balances. Investment, retirement and HSA accounts stay out of Overview cash flow by default (**Include in cash flow** per account). A deposit read from an investment statement also pairs with an unflagged payment whose description names that account's institution (e.g. `ACH:M1 FINANCE` for an M1 IRA deposit); unlinking it puts the payment back into spending.
  - **Account Detail & Reconciliation:** Click any account on Net Worth for its balance chart, transfers in and out, and a period-by-period split of every balance change into transfers, other transactions, and the rest: market growth for investment accounts, and for cash accounts and cards an *unexplained* amount that should be near $0. Periods that fell more than the records explain are flagged (amber badge on Net Worth); offsetting amounts in neighbouring periods (a charge dated near a closing date) count as timing, not a warning. Transfers can be re-typed, including **Borrowing** for margin-loan or credit-line draws (detected automatically from "borrow" descriptions).
  - **Returns After Contributions:** The Investments page shows each account's growth and Modified Dietz return for YTD, 12 months, or all time, net of deposits and withdrawals from linked transfers (or, for payroll-funded plans with no transfers, statement-reported contributions).
  - **Saved & Invested:** The Overview shows how much was put aside rather than spent: contributions to investment, retirement and HSA accounts (linked transfers), 401(k) deductions from paystubs, the employer match from retirement statements (spread evenly over each statement period), transactions in a *savings*-kind category such as *Savings & Investment*, and mortgage principal, less withdrawals back into cash. None of it counts as spending (a positive savings-category row, like a CD maturing into checking, reduces Saved & Invested instead of counting as income). It shows the share of income (income plus the 401(k) deductions and match, since that money never reaches a cash account) and progress toward an optional monthly target (scaled to the selected period like budgets). Withdrawals from retirement accounts and HSAs are flagged on the Overview and the Taxes page with the form to expect (1099-R or 1099-SA).
  - **Mortgage Principal vs. Interest:** Each mortgage payment in the ledger is matched to the statement that billed it (exact amount due, paid 20 days before to 16 days after the due date; or, for the first payment of a year, a statement whose year-to-date totals equal that one payment). Only interest and escrow count as spending in the payment's category; the principal part counts as Saved & Invested and is shown under the payment on the Transactions page. Payments with no matching statement stay whole in spending.
  - **Statement Activity:** Ally statements import every activity row (transfers and interest); M1 brokerage statements import cash movements (deposits, transfers out) and Apex IRA statements import ACH deposits and withdrawals, while dividends and trades stay summarized on the investment statement. Each parser checks that the rows add up (running balance, cash change, or the section totals) and warns on review when they don't. **Documents → Import statement activity** previews, then adds, that activity for statements committed earlier as balances only, without touching their balances or holdings.
  - **Net Worth & Accounts:** Stacked-area asset/liability history from statement snapshots or one-click **Monthly Balance Check-In**, CFPB mortgage principal/interest/escrow paydown tracking, and per-account transaction drill-down.
  - **Investments & Retirement:** Track brokerage, 401(k), IRA, and HSA statements (including Schwab, M1, and employer retirement PDFs), holdings & asset-class/tax-bucket allocation, estimated dividend income, document sync, and interactive multi-decade retirement & contribution projection modeling (with IRS 401(k) caps, employer match formulas, and inflation adjustment).
  - **Paystubs & Taxes:** Gross → Federal/State/FICA/Medicare taxes, 401(k), HSA, and employer match tracking; W-2 and Form 1040 reconciliation against paystubs and IRS contribution limits.
  - **Recurring Bills:** Multi-cadence schedules (`weekly`, `biweekly`, `monthly`, `quarterly`, `semiannual`, `annual`) with schedule anchors (`anchor_date`), automatic bill discovery from ledger history, configurable vendor match modes (`contains`, `starts_with`, `exact`, `regex`), **Auto-generate Regex from Transactions** with live preview and hidden-transfer warnings, credit-card reimbursement/statement-credit offsets, `>= 15%` drift anomaly alerts, and one-click mark-paid from Overview or Recurring Bills.
- **Optional Interactive AI Assistant (Local OpenAI-Compatible or Google Gemini):** Off by default (100% deterministic local mode). Connect a **local OpenAI-compatible inference server** (Ollama, LM Studio, llama.cpp, vLLM) or **Google Gemini** in **Settings** (`Cmd/Ctrl+K`) to ask read-only questions across all sanitized household data (transactions, net worth, investments, mortgages, bills, paystubs, taxes). All AI features (Interactive Assistant, Overview Insights, Category Rule Suggestions, and PDF Assist) route through the active provider, with SQLite computing exact integer-cent math and the assistant auto-navigating and spotlighting HomeBudget's native views and charts (including filtered Transactions Monthly/Category/Merchant charts, Investments holdings/projections, Mortgage P&I charts, Per-Paycheck trends, and Recurring Bills charts).
- **Home Assistant Ready:** Built-in Bearer API token management (`hbt_*`) and `GET /api/v1/integrations/home-assistant/summary` with a ready-to-copy YAML snippet in **Settings**.

---

## Tech Stack & Architecture

| Layer | Technology | Notes |
| --- | --- | --- |
| **Backend** | Rust (Edition 2024), Axum 0.8, Tokio | Serves `/api/v1/*` and optionally the compiled React SPA |
| **Database** | SQLite (WAL mode) via SQLx 0.8 | All monetary amounts stored as integer cents (`i64`); migrations run automatically on startup |
| **Auth** | Argon2id + HttpOnly DB sessions + Bearer tokens | 30-day `hb_session` cookie (`SameSite=Lax`) for web UI; `hbt_*` tokens for integrations |
| **PDF Parsing** | `poppler-utils` (`pdftotext -layout`) | Invoked locally as a subprocess for layout-preserving deterministic extraction |
| **Frontend** | React 19, TypeScript 5.8, Vite 6, Tailwind CSS v4 | Recharts for charts, Lucide icons, dark/light theme |
| **Container** | Multi-stage Docker (`node:22`, `rust:1.93`, `debian:bookworm-slim`) | Single binary + static SPA; includes `poppler-utils` and `/api/v1/health` healthcheck |

In production (or unified local runs), the Rust binary serves both the REST API (`/api/v1/*`) and the compiled frontend bundle (`HOMEBUDGET_FRONTEND_DIR`). In hot-reload dev mode, Vite runs on `:5173` and proxies `/api` requests to the Rust backend on `:8080`.

---

## Repository Structure

```text
HomeBudget/
├── backend/
│   ├── Cargo.toml
│   ├── migrations/
│   │   ├── 0001_initial_schema.sql              # Core ledger, accounts, categories, rules, docs, bills, paystubs
│   │   ├── 0002_taxes_and_mortgages.sql         # Mortgage statements, W-2s, Form 1040 returns
│   │   ├── 0003_bill_credit_offsets.sql         # Credit card statement-credit offsets for bills
│   │   ├── 0004_documents_kind_and_cc_rule.sql  # Widened document_kind CHECK & CC payment rule upgrade
│   │   ├── 0005_investments_and_retirement.sql  # Investment statements, holdings, retirement projection settings
│   │   ├── 0006_bill_schedule_anchor.sql        # Schedule anchor_date for non-monthly recurring bills
│   │   ├── 0007_bill_semiannual_frequency.sql   # Widened recurring_bills frequency CHECK with 'semiannual'
│   │   ├── 0008_bill_vendor_match_type.sql      # Configurable vendor_match_type (contains/starts_with/exact/regex)
│   │   ├── 0009_budget_overrides_and_rollover.sql # Per-month budget overrides & category rollover
│   │   ├── 0010_transfers_and_cash_flow_accounts.sql # Linked transfers between accounts & per-account cash-flow switch
│   │   └── 0011_mortgage_payment_splits.sql # Principal / interest / escrow split of mortgage payments
│   ├── src/
│   │   ├── main.rs                      # Entrypoint, dotenvy, tracing, inbox watcher, Axum server
│   │   ├── lib.rs                       # AppState & shared library exports
│   │   ├── config.rs                    # Environment variable configuration
│   │   ├── date_util.rs                 # Shared calendar month/date utilities
│   │   ├── auth.rs                      # Argon2id passwords, sessions, API tokens, extractors
│   │   ├── error.rs                     # AppError -> HTTP JSON error responses
│   │   ├── db/                          # SQLite init, auto-migrations, starter categories & rules, models
│   │   ├── api/                         # Axum route handlers (dashboard, transactions, rules, inbox, bills, investments, etc.)
│   │   ├── services/                    # analytics/, ai/, bill_patterns.rs, bills_discovery.rs, investments.rs, reports.rs, ingestion.rs, demo.rs
│   │   ├── parsers/                     # CSV, OFX/QFX, pdf/ layout parsers, format detector, filename hints
│   │   ├── rules/                       # Tier 1 rule compiler, Tier 2 merchant memory, NL classifier
│   │   ├── providers.rs                 # Extensibility descriptors for future bank-sync providers
│   │   └── watcher.rs                   # Background polling watcher for <DATA_DIR>/inbox
│   └── tests/
│       ├── integration_api.rs           # Single-binary integration test entry point
│       ├── common/mod.rs                # Isolated TempDir SQLite TestApp, HTTP & seed helpers
│       └── integration/                 # Domain suites (auth_ledger, auth_security, dashboard, bills, rules_transactions, documents_mortgages, investments, ai_assistant, migrations)
├── frontend/
│   ├── package.json
│   ├── vite.config.ts                   # Dev proxy (/api -> http://127.0.0.1:8080)
│   └── src/
│       ├── App.tsx                      # Auth gate, lazy routes, useReducer navigation, shared AI status context
│       ├── components/                  # Layout, AiAssistantDrawer, KpiCard, Modal, MoneyInput, charts/, dashboard/, transactions/, inbox/, investments/, bills/, rules/
│       ├── lib/                         # Typed REST client (api.ts), types/, aiContext.tsx, navigationReducer.ts, investmentProjections.ts, format.ts, spotlight.ts
│       └── pages/                       # Overview, Documents, Transactions, Net Worth, Investments, Mortgage, Paystubs, Taxes, Recurring Bills, Budgets, Settings
├── docker/
│   ├── Dockerfile                       # Multi-stage frontend + backend + lean runtime image
│   └── docker-compose.yml               # Production / Synology Container Manager stack
├── data/                                # Default local runtime directory (gitignored)
│   ├── homebudget.db                    # SQLite database (+ -wal / -shm)
│   ├── inbox/                           # Watched drop folder for statements/bills/paystubs
│   └── archive/YYYY/MM/                 # SHA-256 archived original documents
└── .env.example                         # Example local environment file
```

---

## Prerequisites

- **Rust toolchain:** Rust 1.85+ (Edition 2024; Docker builds with `rust:1.93`) and `cargo`
- **Node.js & npm:** Node.js 22+ and `npm`
- **Poppler (`pdftotext`):** Required for deterministic PDF parsing (CSV/OFX/TXT work without it)
  - Debian / Ubuntu: `sudo apt-get install poppler-utils`
  - Fedora / RHEL: `sudo dnf install poppler-utils`
  - macOS (Homebrew): `brew install poppler`
- **Docker & Docker Compose** (optional, for containerized deployment)

---

## Getting Started (Local Development)

### Option A: Hot-Reload Development Mode (Recommended for Contributors)

Run the backend and frontend in two separate terminals:

1. **Terminal 1 — Rust API server (`http://127.0.0.1:8080`):**
   ```bash
   cd backend
   HOMEBUDGET_DATA_DIR=../data \
   HOMEBUDGET_COOKIE_SECURE=false \
   cargo run
   ```
   *(The backend automatically creates `../data/homebudget.db`, runs all SQLite migrations, seeds starter categories/rules, and starts watching `../data/inbox`.)*

2. **Terminal 2 — Vite React dev server (`http://localhost:5173`):**
   ```bash
   cd frontend
   npm install
   npm run dev
   ```
   Open **http://localhost:5173**. Vite proxies all `/api/*` requests to `http://127.0.0.1:8080`.

### Option B: Unified Single-Server Run (`http://localhost:8080`)

Mirrors how the Docker container runs (Rust serves both `/api/v1/*` and the compiled SPA):

```bash
# 1. Build the frontend production bundle
cd frontend && npm install && npm run build

# 2. Start the Rust server pointing at the compiled frontend
cd ../backend
HOMEBUDGET_DATA_DIR=../data \
HOMEBUDGET_FRONTEND_DIR=../frontend/dist \
HOMEBUDGET_COOKIE_SECURE=false \
cargo run
```
Open **http://localhost:8080**.

> **Note:** After modifying frontend code in Option B, re-run `npm run build` inside `frontend/`. After modifying backend Rust code, restart `cargo run`.

---

## First-Run Onboarding Walkthrough

1. **Create your local admin account:** On first launch (when no users exist in SQLite), HomeBudget displays the one-time setup screen (minimum 8-character password).
2. **Explore with sample data (optional):** Click **"Load 6-Month Demo Data"** on the empty Overview screen (or in **Settings**) to seed realistic accounts, balance snapshots, transactions, recurring bills, and paystubs. You can wipe demo/financial data anytime from **Settings**.
3. **Add accounts & ingest real documents:**
   - Drag and drop `.csv`, `.ofx`, `.qfx`, `.pdf`, or `.txt` files onto **Documents**, **or** copy them into `./data/inbox/` (picked up automatically within `HOMEBUDGET_WATCH_INTERVAL_SECS`, default 5s).
   - Review parsed rows side-by-side against the original document under **Documents → Needs review** and click **Approve & commit** to write them into the ledger and record balance snapshots.
4. **Tune rules, budgets, bills & investments:**
   - Set monthly budgets, rollover, or **Suggest from history** on **Budgets**; tweak/test regex categorization rules and manage categories under **Settings**.
   - On **Recurring Bills**, click **Auto-Find Bills** to detect recurring charges and credit-card offsets, or use **Auto-generate from Transactions** to build resilient regex match patterns.
   - Use **Net Worth → Monthly Balance Check-In** to update all account balances at once, **Investments** to sync retirement/brokerage statements and model long-term projections, and **Documents** to audit, reimport or download archived source files.

---

## Configuration & Environment Variables

HomeBudget loads `.env` automatically via `dotenvy` if present in the working directory (see [`.env.example`](.env.example)), and environment variables always take precedence:

| Variable | Default | Description |
| --- | --- | --- |
| `HOMEBUDGET_HOST` | `0.0.0.0` | Interface address to bind |
| `HOMEBUDGET_PORT` | `8080` | HTTP listen port |
| `HOMEBUDGET_DATA_DIR` | `./data` | Root directory for `homebudget.db`, `inbox/`, and `archive/` |
| `HOMEBUDGET_FRONTEND_DIR` | `./frontend/dist` | Path to compiled React SPA (if `index.html` exists, served as SPA fallback) |
| `HOMEBUDGET_COOKIE_SECURE` | `false` | Sets `Secure` flag on session cookies. **Use `false` for local HTTP, `true` behind HTTPS reverse proxies** |
| `HOMEBUDGET_WATCH_INTERVAL_SECS` | `5` | Polling interval (seconds) for the watched `<DATA_DIR>/inbox` folder |
| `TZ` | system (UTC in Docker) | IANA time zone (e.g. `America/New_York`) used for "today" / "this month": bill due & paid dates, balance check-ins, default months |
| `AI_PROVIDER` | *(auto / disabled)* | Optional explicit AI provider: `disabled`, `openai_compatible`, or `gemini` (Settings UI overrides env) |
| `OPENAI_BASE_URL` | *(unset)* | Base URL for local or remote OpenAI-compatible inference (e.g., `http://localhost:11434/v1` for Ollama) |
| `OPENAI_MODEL` | *(unset / `auto`)* | Optional model name for OpenAI-compatible inference; auto-discovered from `/models` when unset |
| `OPENAI_API_KEY` | *(unset)* | Optional Bearer key for OpenAI-compatible endpoints (not required for local Ollama / llama.cpp) |
| `GEMINI_API_KEY` | *(unset)* | Optional Google Gemini API key (can also be configured in **Settings**; DB setting takes precedence) |
| `GEMINI_MODEL` | *(unset / `auto`)* | Optional Gemini model override; when unset, models are auto-discovered and ranked per task with cross-tier fallback |
| `RUST_LOG` | `homebudget=info,tower_http=info` | Standard `tracing_subscriber` log filter |

---

## Data Storage, Security & Privacy

- **Local-First Storage:** Everything lives inside `HOMEBUDGET_DATA_DIR`:
  - `homebudget.db` (+ `-wal` / `-shm`): SQLite database in WAL mode with foreign keys enabled.
  - `inbox/`: Watched folder; ingested files are moved out after staging.
  - `archive/YYYY/MM/`: Permanent archive of original uploaded statements, bills, paystubs, and tax documents.
- **Monetary Precision:** All dollar amounts in the database and API use integer cents (`*_cents: i64`) to prevent floating-point rounding bugs.
- **Authentication:**
  - Passwords hashed with **Argon2id**.
  - Web sessions use `HttpOnly`, `SameSite=Lax` cookies (`hb_session`, 30-day TTL) stored as SHA-256 hashes in SQLite.
  - Integration endpoints (e.g., Home Assistant) authenticate with revocable Bearer tokens (`Authorization: Bearer hbt_...`), also stored hashed.
- **AI Privacy Guardrails:**
  - AI is **disabled by default** — HomeBudget runs 100% locally with zero outbound network calls unless you explicitly enable a provider.
  - Supports **100% local inference** via any OpenAI-compatible LAN/loopback server (Ollama, LM Studio, llama.cpp, vLLM).
  - Read-only assistant tools omit raw PII (`employee_name`, `last_four`, `raw_description`, `extracted_text`, auth tables) and regex-redact SSNs, emails, phone numbers, and long digit sequences before sending structured numeric data to any model.
  - Raw **W-2 and Form 1040 PDF uploads** are hard-blocked (`403 Forbidden`) from external cloud AI PDF Assist.

---

## API Overview

All API routes are mounted under `/api/v1` (max request body size: **50 MB** for batch statement uploads). Except `/api/v1/health` and `/api/v1/auth/{status,setup,login,logout}`, endpoints require an authenticated session cookie (or Bearer token on integration endpoints).

| Route Prefix | Purpose |
| --- | --- |
| `GET /api/v1/health` | Public health check (`status`, `service`, `version`) |
| `/api/v1/auth/*` | Initial setup, login/logout, `/me`, password change, Bearer API token CRUD & revocation |
| `/api/v1/dashboard/overview` | Multi-timeframe overview (`?timeframe=month\|3m\|6m\|ytd\|12m\|all\|custom&month=YYYY-MM&start=...&end=...`) |
| `/api/v1/dashboard/net-worth` | Historical net worth series (`?months=N`) |
| `/api/v1/dashboard/savings-target` | Monthly Saved & Invested target: `GET`, `PUT {monthly_target_cents}` (`null` or `0` clears it) |
| `/api/v1/transactions/*` | Filterable/paginated ledger (`search`, `search_regex`, `merchant`, `account_id`, `category_id` or `__uncategorized__`, `document_id`, `has_document`, `month`, `from_date`, `to_date`, `direction`, `min_amount_cents`, `max_amount_cents`, `sort_by`, `include_transfers`, `include_excluded`), `/summary` monthly/category/merchant rollups, single/bulk updates, similar-tx propagation |
| `/api/v1/transfers/*` | Linked transfers between accounts: list (`account_id`), link a transaction to its other leg (`other_tx_id`) or to a balance-only account (`counterparty_account_id`), `/candidates/{tx_id}`, `/auto-match`, change kind (`PATCH {kind}`), unlink |
| `/api/v1/accounts/*` | Account CRUD, balance snapshots, bulk Monthly Balance Check-In, `/{id}/detail` (reconciled balance history + transfers), `/balance-warnings` |
| `/api/v1/budgets/month` | Monthly budget view: per-category spent vs. budget + rollover, pacing inputs, 12-month history |
| `/api/v1/categories/*` | Expense/income/transfer/savings categories, monthly budget targets and rollover settings, `/budget-suggestions`, and `/normalize-budgets` |
| `/api/v1/inbox/*` | Multi-file upload, watched folder scan, `/vault` archived document browser, side-by-side preview, reparse / `/reparse-all`, `/statement-activity` (GET preview / POST import of activity from balance-only statements), account reassignment, commit, discard, optional cascade delete (`?delete_records=true`), raw document file serving |
| `/api/v1/rules/*` | Categorization rule CRUD, retroactive rule application, natural-language purchase classifier |
| `/api/v1/parsers/*` | Saved custom CSV column-mapping and PDF regex parser profiles |
| `/api/v1/bills/*` | Recurring bills CRUD, bulk creation, auto-discovery, dismiss/reset candidates, `/pattern/preview`, `/pattern/generate` regex auto-generation, mark/unmark paid |
| `/api/v1/investments/*` | Investments & retirement overview, document sync (`/sync-documents`), statement & holding CRUD, `/returns?range=` (`ytd`, `12m` or `all`: growth net of contributions), saved projection settings (`/projection-settings`) |
| `/api/v1/paystubs/*` | Paystub CRUD and yearly YTD tax/401(k)/HSA summary |
| `/api/v1/mortgages/*` | Mortgage statements CRUD and principal/interest split overview |
| `/api/v1/taxes/*` | W-2 forms, Form 1040 returns, yearly reconciliation overview, and retirement/HSA withdrawals |
| `/api/v1/ai/*` | Unified AI status/config/model discovery (Local OpenAI-compatible or Gemini), interactive SSE assistant (`/chat`, `/chat/stream`), timeframe insights, category rule suggestions, PDF assist |
| `/api/v1/integrations/*` | Home Assistant summary sensor endpoint (Bearer token or session), providers list, system diagnostics, demo data load/clear |

---

## Testing & Quality Checks

### Running Tests & Lints

```bash
# Backend: all unit + integration tests
cd backend
cargo test

# Backend: unit tests only (fast pure-Rust tests: parsers, rules, bill engine, auth primitives, AI)
cargo test --lib

# Backend: integration tests only (single compiled binary covering HTTP + SQLite)
cargo test --test integration_api

# Backend: run a single integration domain module or test by name filter
cargo test --test integration_api auth_security
cargo test --test integration_api bills
cargo test --test integration_api test_dashboard_overview_timeframes

# Backend: control parallelism (useful for deterministic timing or CPU caps)
cargo test --test integration_api -- --test-threads=4
cargo test --test integration_api -- --test-threads=1

# Backend: strict Clippy lints across library, binary, and test targets
cargo clippy --all-targets -- -D warnings

# Frontend: TypeScript typecheck + Vite production bundle
cd ../frontend
npm run build
```

> **Frontend automated test suites (planned):** Vitest unit/component tests (`npm test`) and Playwright E2E smoke tests (`npm run test:e2e`) are tracked in [`Test_Refactor.md`](Test_Refactor.md) (`T7`, `T10`, `T11`). Until those tasks land, `npm run build` (`tsc --noEmit && vite build`) is the primary frontend verification command.

### CPU-Friendly Local Builds & Test Runs

Compiling Rust or running parallel test suites can saturate all CPU cores on a workstation. To keep desktop apps responsive on Linux, pin worker cores and lower CPU/I/O priority (and cap test threads / Cargo build jobs):

```bash
# Example on a 12-core machine: cap to 7 cores (<= ~58% CPU) with low scheduling & I/O priority
taskset -c 0-6 nice -n 15 ionice -c 3 bash -c 'cd backend && CARGO_BUILD_JOBS=4 cargo test -- --test-threads=4'
taskset -c 0-6 nice -n 15 ionice -c 3 bash -c 'cd backend && CARGO_BUILD_JOBS=4 cargo clippy --all-targets -- -D warnings'
taskset -c 0-6 nice -n 15 ionice -c 3 bash -c 'cd frontend && UV_THREADPOOL_SIZE=4 npm run build'
```

### How Backend Integration Tests Work

All integration tests compile into one binary ([`backend/tests/integration_api.rs`](backend/tests/integration_api.rs)) to keep Rust link times fast while organizing suites by domain under `backend/tests/integration/`:

- **Full SQLite isolation:** Every test creates its own [`TestApp`](backend/tests/common/mod.rs) backed by a fresh `TempDir` SQLite database initialized via `homebudget::db::init_db` (applying all embedded migrations `0001`–`0008` and starter category/rule seeds) and dispatches HTTP requests directly through the production Axum router via `tower::ServiceExt::oneshot`. Tests share zero mutable state and run safely in parallel.
- **Fast auth vs. real Argon2:**
  - Non-auth tests call `setup_authenticated_app()`, which inserts a user row and real session token directly into SQLite (avoiding ~300–350ms debug-mode Argon2 hashing per test while still exercising the real `AuthUser` session cookie extractor on every request).
  - Auth & security tests (`auth_ledger.rs`, `auth_security.rs`) call `setup_app()` and hit `/api/v1/auth/setup`, `/auth/login`, and `/auth/password` so real Argon2id hashing and `Set-Cookie` headers stay covered end to end.
- **Shared HTTP & fixture helpers:** `TestApp` provides typed JSON/raw helpers (`get_json`, `post_json`, `patch_json`, `put_json`, `delete_json`, `get_bearer_json`, `get_raw`, `post_raw`) plus fixture builders (`seed_account`, `seed_tx`, `category_id`).

#### Adding a New Integration Test Module

1. Create `backend/tests/integration/<domain>.rs` with a `//!` module doc header and `#[tokio::test]` functions using helpers from `crate::common::*`:
   ```rust
   //! Integration tests for <domain>.

   use axum::http::StatusCode;
   use crate::common::setup_authenticated_app;

   #[tokio::test]
   async fn test_example() {
       let app = setup_authenticated_app().await;
       let (status, body) = app.get_json("/api/v1/accounts").await;
       assert_eq!(status, StatusCode::OK);
       assert!(body.is_array());
   }
   ```
2. Register `mod <domain>;` in [`backend/tests/integration/mod.rs`](backend/tests/integration/mod.rs).
3. Run your new suite directly: `cargo test --test integration_api <domain>`.

### Database Schema Changes

- Add new SQL migrations sequentially under `backend/migrations/` (e.g., `0009_my_change.sql`).
- Migrations are embedded at compile time via `sqlx::migrate!("./migrations")` and execute automatically when the server starts or tests initialize a fresh temporary SQLite database.
- Treat applied migrations as **append-only**: never edit or delete an already-applied migration file, because `sqlx` validates applied versions and SHA-384 checksums against `_sqlx_migrations` on startup. To modify or undo a previous change, add a new forward migration.

---

## Docker & Synology NAS Deployment

The repository includes a multi-stage [Dockerfile](docker/Dockerfile) and [docker-compose.yml](docker/docker-compose.yml) tuned for low-memory single-container operation (384 MB memory limit, `poppler-utils` pre-installed, non-root `homebudget` user).

1. **Build the image** (or transfer the repo to your NAS, e.g., `/volume1/docker/homebudget`):
   ```bash
   docker build -f docker/Dockerfile -t homebudget:latest .
   ```
2. **Configure volumes & environment** in [`docker/docker-compose.yml`](docker/docker-compose.yml):
   - Mount your persistent host directory to `/data` (holds `homebudget.db`, `archive/`, and `inbox/`).
   - Optionally mount an SMB-shared Synology folder directly to `/data/inbox` so you can drop statements from your laptop or phone.
   - Ensure `HOMEBUDGET_COOKIE_SECURE: "true"` when serving over HTTPS (or `"false"` if accessing strictly over plain LAN HTTP).
3. **Start the container** via Synology Container Manager → Project or CLI:
   ```bash
   docker compose -f docker/docker-compose.yml up -d --build
   ```
4. **Reverse Proxy:** Route your HTTPS domain (e.g., `https://budget.example.com`) → `http://<NAS_IP>:8085`.
5. **Backups:** Back up `/volume1/docker/homebudget/data` via Synology Hyper Backup or Btrfs Snapshots — that single directory contains your entire SQLite database and archived statements.

---

## Troubleshooting

- **Login redirects back to sign-in on local HTTP:** Verify `HOMEBUDGET_COOKIE_SECURE=false` is set when accessing over `http://` (browsers drop `Secure` cookies on non-HTTPS hosts other than `localhost` in some setups).
- **PDF uploads fail to extract text:** Ensure `pdftotext` (`poppler-utils`) is installed and on `PATH`. You can verify detection in **Settings → System Info** (`pdftotext_available`).
- **Watched folder not picking up files:** Check `HOMEBUDGET_DATA_DIR` (the watcher polls `<HOMEBUDGET_DATA_DIR>/inbox`) and ensure the user/container has read/write permissions to move files into `<HOMEBUDGET_DATA_DIR>/archive/`.
- **API returns 404 or old behavior after pulling changes:** Rebuild the frontend (`cd frontend && npm run build`) if running in unified mode, and restart `cargo run` so the updated Rust binary is running.
