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
  - **Two Intake Channels:** Multi-file drag-and-drop in the web UI **or** drop files into the watched folder (`<DATA_DIR>/inbox`, ideal for an SMB share). Files are SHA-256 deduplicated, archived under `<DATA_DIR>/archive/YYYY/MM/`, and reviewed side-by-side before committing.
- **Three-Tier Categorization & Rules Engine:**
  - **Tier 1 — Deterministic Rules:** Priority-ordered `contains`, `starts_with`, `exact`, and `regex` rules with full create/edit/pause/delete UI, a built-in live pattern tester, and one-click retroactive execution across all transactions.
  - **Tier 2 — Learned Merchant Memory:** Store-number-aware normalization (e.g., `COSTCO GAS #2231` and `Costco Gas #0817` match each other without colliding with `Costco Whse`) that learns from your ledger history.
  - **Natural-Language Classification & Bulk Propagation:** Describe what a purchase was right on a transaction row to auto-bucket it; recategorizing a single transaction detects other matching transactions for that merchant and offers one-click **Apply to all matching** and **Apply & Save Rule**.
- **Net Worth, Mortgages, Paystubs, Taxes & Recurring Bills:**
  - **Net Worth & Accounts:** Stacked-area asset/liability history from statement snapshots or one-click **Monthly Balance Check-In**, CFPB mortgage principal/interest/escrow paydown tracking, and per-account transaction drill-down.
  - **Paystubs & Taxes:** Gross → Federal/State/FICA/Medicare taxes, 401(k), HSA, and employer match tracking; W-2 and Form 1040 reconciliation against paystubs and IRS contribution limits.
  - **Recurring Bills:** Automatic bill discovery from ledger history, auto-matching of monthly charges, credit-card reimbursement/statement-credit offsets, `>= 15%` drift anomaly alerts, and one-click mark-paid from Overview or Bills.
- **Optional Interactive AI Assistant (Local OpenAI-Compatible or Google Gemini):** Off by default (100% deterministic local mode). Connect a **local OpenAI-compatible inference server** (Ollama, LM Studio, llama.cpp, vLLM) or **Google Gemini** in **Settings** (`Cmd/Ctrl+K`) to ask read-only questions across all sanitized household data (transactions, net worth, mortgages, bills, paystubs, taxes). All AI features (Interactive Assistant, Overview Insights, Category Rule Suggestions, and PDF Assist) route through the active provider, with SQLite computing exact integer-cent math and the assistant auto-navigating and spotlighting HomeBudget's native views and charts (including filtered Transactions Monthly/Category/Merchant charts, Mortgage P&I charts, Per-Paycheck trends, and Recurring Bills charts).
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
│   │   └── 0004_documents_kind_and_cc_rule.sql  # Widened document_kind CHECK & CC payment rule upgrade
│   ├── src/
│   │   ├── main.rs                      # Entrypoint, dotenvy, tracing, inbox watcher, Axum server
│   │   ├── lib.rs                       # AppState & shared library exports
│   │   ├── config.rs                    # Environment variable configuration
│   │   ├── date_util.rs                 # Shared calendar month/date utilities
│   │   ├── auth.rs                      # Argon2id passwords, sessions, API tokens, extractors
│   │   ├── error.rs                     # AppError -> HTTP JSON error responses
│   │   ├── db/                          # SQLite init, auto-migrations, starter categories & rules, models
│   │   ├── api/                         # Axum route handlers (dashboard, transactions, rules, inbox, bills, etc.)
│   │   ├── services/                    # analytics/, ai/, reports.rs, ingestion.rs, bills_discovery.rs, demo.rs
│   │   ├── parsers/                     # CSV, OFX/QFX, pdf/ layout parsers, format detector, filename hints
│   │   ├── rules/                       # Tier 1 rule compiler, Tier 2 merchant memory, NL classifier
│   │   ├── providers.rs                 # Extensibility descriptors for future bank-sync providers
│   │   └── watcher.rs                   # Background polling watcher for <DATA_DIR>/inbox
│   └── tests/
│       └── integration_api.rs           # End-to-end API & SQLite integration tests
├── frontend/
│   ├── package.json
│   ├── vite.config.ts                   # Dev proxy (/api -> http://127.0.0.1:8080)
│   └── src/
│       ├── App.tsx                      # Auth gate, lazy routes, useReducer navigation, shared AI status context
│       ├── components/                  # Layout, AiAssistantDrawer, KpiCard, Modal, MoneyInput, charts/, dashboard/, transactions/, inbox/, bills/, rules/
│       ├── lib/                         # Typed REST client (api.ts), types/, aiContext.tsx, navigationReducer.ts, format.ts, spotlight.ts
│       └── pages/                       # Overview, Inbox, Transactions, Net Worth, Paystubs, Taxes, Bills, Rules, Settings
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
   - Drag and drop `.csv`, `.ofx`, `.qfx`, `.pdf`, or `.txt` files into **Inbox & Staging**, **or** copy them into `./data/inbox/` (picked up automatically within `HOMEBUDGET_WATCH_INTERVAL_SECS`, default 5s).
   - Review parsed rows side-by-side against the original document in **Inbox & Staging** and click **Commit** to write them into the ledger and record balance snapshots.
4. **Tune rules, budgets & bills:**
   - Edit monthly category budgets or tweak/test regex categorization rules under **Rules & Budgets**.
   - On **Monthly Bills**, click **Auto-Find Bills** to detect recurring charges and credit-card offsets from your ledger.
   - Use **Net Worth → Monthly Balance Check-In** to update all account balances at once.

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

All API routes are mounted under `/api/v1` (max request body size: **50 MB** for batch statement uploads). Except `/api/v1/health` and `/api/v1/auth/{status,setup,login}`, endpoints require an authenticated session cookie (or Bearer token on integration endpoints).

| Route Prefix | Purpose |
| --- | --- |
| `GET /api/v1/health` | Public health check (`status`, `service`, `version`) |
| `/api/v1/auth/*` | Initial setup, login/logout, password change, Bearer API token CRUD |
| `/api/v1/dashboard/overview` | Multi-timeframe overview (`?timeframe=month\|3m\|6m\|ytd\|12m\|all\|custom&month=YYYY-MM&start=...&end=...`) |
| `/api/v1/dashboard/net-worth` | Historical net worth series (`?months=N`) |
| `/api/v1/transactions/*` | Filterable/paginated ledger (`search`, `merchant`, `account_id`, `category_id` or `__uncategorized__`, `month`, `from_date`, `to_date`, `direction`, `min_amount_cents`, `max_amount_cents`, `sort_by`, `include_transfers`, `include_excluded`), `/summary` monthly/category/merchant rollups, single/bulk updates, similar-tx propagation |
| `/api/v1/accounts/*` | Account CRUD, balance snapshots, bulk Monthly Balance Check-In |
| `/api/v1/categories/*` | Expense/income/transfer/savings categories and monthly budget targets |
| `/api/v1/inbox/*` | Multi-file upload, watched folder scan, side-by-side preview, reparse, commit, discard, raw document file serving |
| `/api/v1/rules/*` | Categorization rule CRUD, retroactive rule application, natural-language purchase classifier |
| `/api/v1/parsers/*` | Saved custom CSV column-mapping and PDF regex parser profiles |
| `/api/v1/bills/*` | Recurring bills CRUD, auto-discovery, dismiss/reset candidates, mark paid |
| `/api/v1/paystubs/*` | Paystub CRUD and yearly YTD tax/401(k)/HSA summary |
| `/api/v1/mortgages/*` | Mortgage statements CRUD and principal/interest split overview |
| `/api/v1/taxes/*` | W-2 forms, Form 1040 returns, and yearly reconciliation overview |
| `/api/v1/ai/*` | Unified AI status/config/model discovery (Local OpenAI-compatible or Gemini), interactive SSE assistant (`/chat`, `/chat/stream`), timeframe insights, category rule suggestions, PDF assist |
| `/api/v1/integrations/*` | Home Assistant summary sensor endpoint, system diagnostics, demo data load/clear |

---

## Testing & Quality Checks

Run backend unit & integration tests, Clippy lints, and the frontend TypeScript + Vite build:

```bash
# Backend unit tests (parsers, rules, merchant memory, bill discovery, AI ranking)
# + end-to-end SQLite/HTTP integration tests
cd backend
cargo test
cargo clippy --all-targets

# Frontend TypeScript check + production bundle
cd ../frontend
npm run build
```

### Database Schema Changes

- Add new SQL migrations sequentially under `backend/migrations/` (e.g., `0005_my_change.sql`).
- Migrations are embedded at compile time via `sqlx::migrate!("./migrations")` and execute automatically when the server starts or tests initialize a fresh temporary SQLite database.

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
