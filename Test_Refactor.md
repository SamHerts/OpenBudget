# Test Suite Audit & Refactor Plan

Audit of the HomeBudget / OpenBudget test setup (as of `2026-12-17`) plus a set of **disjoint, independently executable tasks** so improvements can be tackled one piece at a time across sessions.

---

## 1. Baseline Snapshot

| Layer | Current Count | Tooling | Measured Runtime |
| --- | --- | --- | --- |
| **Backend unit tests** | **45** (`#[test]` across 11 modules) | Built-in `cargo test` (`libtest`) | **0.21s** (4 threads) / **0.71s** (serial) |
| **Backend integration tests** | **12** (`#[tokio::test]` in `backend/tests/integration_api.rs`, 3,237 LOC) | `tower::ServiceExt::oneshot` + `TempDir` SQLite | **1.27s** (default) / **1.60s** (4 threads) / **5.34s** (serial) |
| **Frontend tests** | **0** (~24.9k LOC total; ~1,218 LOC pure TS logic) | None (`tsc --noEmit && vite build` only) | — |
| **CI & Coverage** | None | No `.github/workflows`, no `cargo-llvm-cov` / `cargo-nextest` | — |

---

## 2. Audit Findings

### 2.1 Code & Edge-Case Coverage

#### Strong Coverage Today
- **Deterministic parsers** (`backend/src/parsers/` — 19 unit tests): CSV (Chase, Capital One), OFX SGML, institution PDF statements (Amex Platinum, UWCU Checking & Visa, PennyMac Mortgage, ORNL Paystubs, M1/Schwab Investments, W-2 & IRS Form 1040 2024/2025), garbled-PDF `forced_pdf_kind` fallback, filename hints, and date/money parsing.
- **Recurring bills & pattern engine** (`backend/src/services/analytics/bills.rs`, `bill_patterns.rs`, `bills_discovery.rs` — 13 unit tests + 2 integration tests): Month-end clamping, gapless/disjoint billing windows, early/late boundary posting, multi-cadence schedules (weekly/biweekly/monthly/quarterly/semiannual/annual), data freshness (`awaiting` vs. `overdue`), credit offsets, regex generation/pruning, and hidden-transfer reporting.
- **Core backend API integration** (`backend/tests/integration_api.rs` — 12 tests): Multi-timeframe overview, category budget normalization, rule editing & similar-tx propagation, investments overview/holdings/projections, OpenAI-compatible AI streaming (mock HTTP server), migration `0004`, and document cascade delete + missing-document filtering.

#### Coverage & Edge-Case Gaps
- **Zero frontend tests:** Pure client-side business logic has no automated tests:
  - `frontend/src/lib/investmentProjections.ts` (302 LOC — compound retirement & contribution projections)
  - `frontend/src/lib/navigationReducer.ts` (382 LOC — cross-tab filter/navigation intents & back-stack state)
  - `frontend/src/components/bills/types.ts` (319 LOC — schedule description, frequency normalization, payload mapping)
  - `frontend/src/components/transactions/filters.ts` (118 LOC — filter reducer & intent application)
  - `frontend/src/lib/format.ts` (97 LOC — currency, percent, month shifting/formatting)
  - Client-side regex preview helpers in `BillPatternEditor.tsx` and `RulesTab.tsx`
- **Untested backend HTTP endpoints & edge cases:**
  - **Auth & security (`api/auth.rs`, `auth.rs`):** `/login`, `/logout`, `/me`, `/password`, `DELETE /tokens/{id}`, `401 Unauthorized` enforcement on protected routes, expired sessions, wrong passwords, short-password `400`, duplicate `/setup` lockout, and revoked/invalid Bearer tokens.
  - **Paystubs & Taxes APIs (`api/paystubs.rs`, `api/taxes.rs`):** CRUD, `/paystubs/summary` YTD math, `/taxes/overview` W-2/1040/paystub reconciliation and IRS limits.
  - **Parser profiles & Inbox operations (`api/parsers.rs`, `api/inbox.rs`):** Multipart `/inbox/upload`, `/reparse`, `/reparse-all`, `/discard`, `PATCH /inbox/{id}` account reassignment, duplicate SHA-256 rejection, and `/parsers` CRUD.
  - **Accounts, Demo & Reports (`api/accounts.rs`, `services/demo.rs`, `services/reports.rs`):** `/accounts/check-in` bulk balance check-in, account update/delete cascade, `/integrations/demo/load` & `/demo/clear`.
  - **AI privacy guardrails & tool handlers (`api/ai.rs`, `services/ai/tools/handlers.rs`):** Hard `403 Forbidden` block preventing raw W-2 / Form 1040 PDFs from being sent to cloud AI Assist; most of the 1,087-LOC read-only AI tool handlers.
  - **Transactions edge cases (`api/transactions.rs`):** `POST /transactions/bulk` (bulk categorize, bulk transfer toggle, bulk delete), `DELETE /transactions/{id}`, invalid `search_regex` `400`, and pagination bounds.
- **No quantitative coverage metrics:** No `cargo-llvm-cov` or Vitest coverage report is configured.

### 2.2 Execution Efficiency & Parallelization

- **Parallelization works cleanly out of the box:** Rust's `libtest` runs unit and integration tests concurrently across worker threads. Every integration test creates an isolated `TempDir` + SQLite DB via `setup_test_app()`, so there is **no shared mutable state**:
  - Unit tests: **0.71s serial → 0.21s on 4 threads** (~3.4× speedup).
  - Integration tests: **5.34s serial → 1.60s on 4 threads → 1.27s default** (~4.2× speedup).
- **Primary bottleneck (~75–80% of integration test CPU time):**
  - 11 of 12 integration tests call `POST /api/v1/auth/setup`, which runs full production `Argon2::default()` password hashing in unoptimized debug mode (~300–350ms per test).
  - Each test also spins up a disk-backed SQLite file in `/tmp` and runs all 8 migrations + starter seeds.
  - Bypassing Argon2 for non-auth tests (via a shared helper inserting a test user + session directly into SQLite) while reserving real Argon2 for dedicated auth tests will drop integration runtime from ~1.3s to **<0.25s** and cut total CPU usage by ~4–5×.
- **Monolithic single test file (`backend/tests/integration_api.rs`):**
  - Single integration binary is good for Rust link times, **but** individual tests are 200–400 line multi-step mega-tests where late failures require running all earlier steps and obscure which behavior regressed.

### 2.3 Documentation Quality

- **Inside tests:**
  - Descriptive snake_case names and numbered step comments (`// 1. ...`) exist in `integration_api.rs`.
  - **Zero** module doc headers (`//!`) or doc comments (`///`) in `backend/tests/integration_api.rs`, `backend/src/parsers/pdf/tests.rs`, or `backend/src/rules/tests.rs`.
  - The 25-line `/api/v1/auth/setup` + cookie-parsing boilerplate is copy-pasted **11 times** across `integration_api.rs`.
- **In `README.md`:**
  - Documents baseline commands (`cargo test`, `cargo clippy --all-targets`, `npm run build`), but has drifted behind the codebase:
    - Migration list stops at `0004` (`0005`–`0008` are missing).
    - Missing newer pages/features (`Investments`, `Source Documents`, bill regex patterns, budget normalization).
    - Doesn't document how to run targeted tests, thread/CPU limits, or frontend test commands (once added).

---

## 3. Disjoint Refactor & Coverage Tasks

Each task below is designed to be worked **independently** in its own PR/commit. Check off items as they are completed.

> **Dependency note:** `T2`–`T6` can run in any order, though completing **`T1` first** gives all subsequent backend integration tests fast, clean helpers (`setup_authenticated_app()`, JSON request builders) and avoids adding more boilerplate to `integration_api.rs`. `T7`, `T8`, `T9`, and `T11` are independent of backend refactors; `T10` builds on the Vitest setup from `T7`.

---

### `T1` — Extract Shared Backend Integration Harness & Modularize `integration_api.rs`
- **Depends on:** None (recommended first for backend work)
- **Goal:** Eliminate the 11× copy-pasted setup boilerplate, speed up non-auth integration tests by ~4–5× by avoiding debug-mode Argon2 in setup, and split the 3,237-LOC monolith into domain submodules while keeping a **single compiled integration binary** (fast link times).
- **Files:**
  - `backend/tests/integration_api.rs` (entry point declaring submodules + `//!` module docs)
  - `backend/tests/common/mod.rs` (new: `TestApp`, `setup_app()`, `setup_authenticated_app()` via direct user/session insert, `get_json()`, `post_json()`, `patch_json()`, `delete_json()`, `seed_account()`, `seed_tx()`)
  - `backend/tests/integration/*.rs` (domain modules: `auth_ledger.rs`, `dashboard.rs`, `rules_transactions.rs`, `bills.rs`, `documents_mortgages.rs`, `investments.rs`, `ai_assistant.rs`, `migrations.rs`)
- **Checklist:**
  - [x] Create `backend/tests/common/mod.rs` with typed HTTP helpers and fast `setup_authenticated_app()` (inserting user + session directly, bypassing Argon2).
  - [x] Keep real Argon2 hashing in auth-specific tests.
  - [x] Split `backend/tests/integration_api.rs` into domain submodules under one binary entry so link time stays fast.
  - [x] Add `//!` module docs explaining how `TestApp`, temp SQLite DBs, and helpers work.
  - [x] Verify all existing tests pass and record before/after execution timing.
- **Measured Results (`cargo test --test integration_api`, 12 tests, `taskset -c 0-6`):**
  - **Serial (`--test-threads=1`):** `5.63s` → **`1.21s`** (~4.65× faster; ~78.5% CPU reduction)
  - **4 threads (`--test-threads=4`):** `1.61s` → **`0.62s`** (~2.6× faster; all 11 non-auth tests finish in **`0.30s`**, with remaining wall time spent in the single real-Argon2 test in `auth_ledger.rs`)
  - **Default threads:** `1.17s` → **`0.66s`** (~1.8× faster)
  - **Size:** `3,237 LOC` monolith → `2,464 LOC` across `integration_api.rs`, `common/mod.rs`, and 8 domain modules under `backend/tests/integration/` (-773 LOC boilerplate)
  - **Checks:** `cargo test` (45 unit + 12 integration) and `cargo clippy --all-targets -- -D warnings` pass cleanly.

---

### `T2` — Auth, Session & Security Edge-Case Tests
- **Depends on:** None (cleaner after `T1`)
- **Goal:** Lock down authentication, authorization, session lifecycle, and API token security.
- **Files:** `backend/src/auth.rs`, `backend/src/api/auth.rs`, `backend/tests/integration/auth_security.rs`, `backend/tests/integration/mod.rs`
- **Checklist:**
  - [x] Reject unauthenticated (`401`) requests on protected routes (accounts, transactions, bills, inbox, AI, settings).
  - [x] Test `/auth/setup` short-password rejection (`400`) and duplicate-setup lockout (`409 Conflict`).
  - [x] Test `/auth/login` (valid + wrong password + unknown user), `/auth/me`, and `/auth/logout` (session invalidated after logout).
  - [x] Test `/auth/password` change (rejects bad current password, invalidates old password, new password logs in).
  - [x] Test expired session token rejection (`expires_at` in the past).
  - [x] Test Bearer API token (`hbt_*`) creation, valid access to `/integrations/home-assistant/summary`, invalid token `401`, and `DELETE /auth/tokens/{id}` revocation.
- **Measured Results (`taskset -c 0-6`, `--test-threads=4`):**
  - **Unit tests (`backend/src/auth.rs`):** +4 unit tests (`45` → **`49`** total in **`0.19s`**) covering `sha256_hex`, `generate_random_token`, cookie security attributes (`HttpOnly`, `SameSite=Lax`, `Secure`, `Max-Age=0`), short-password rejection, and malformed-hash rejection.
  - **Integration tests (`backend/tests/integration/auth_security.rs`):** +6 tests (`12` → **`18`** total in **`2.65s`**; `auth_security` alone runs in **`2.59s`** with real Argon2 password hashing/verification across setup, login, and password change; non-Argon2 security tests use `setup_authenticated_app()`). Also verified anti-enumeration error parity on login, `password_hash`/`token_hash` non-serialization, multi-session logout isolation, `AuthUser` rejection of `hbt_*` Bearer tokens, `last_used_at` tracking, and cross-user token revocation isolation.
  - **Checks:** `cargo test -- --test-threads=4` (49 unit + 18 integration) and `cargo clippy --all-targets -- -D warnings` pass cleanly.

---

### `T3` — Paystubs, Taxes & Accounts Check-In API Tests
- **Depends on:** None (cleaner after `T1`)
- **Goal:** Cover untested personal-finance vertical endpoints (paystubs, W-2/1040 tax reconciliation, accounts check-in/cascade).
- **Files:** `backend/src/api/paystubs.rs`, `backend/src/api/taxes.rs`, `backend/src/api/accounts.rs`, new integration module `paystubs_taxes_accounts.rs`
- **Checklist:**
  - [ ] `POST`/`GET`/`DELETE /api/v1/paystubs` + `GET /api/v1/paystubs/summary?year=...` YTD math (gross, taxes, 401k, HSA, effective tax rate, take-home rate).
  - [ ] `POST`/`DELETE /api/v1/taxes/w2`, `POST`/`DELETE /api/v1/taxes/returns`, and `GET /api/v1/taxes/overview` reconciliation against paystubs, mortgage YTD interest, and IRS limits.
  - [ ] `POST /api/v1/accounts/check-in` bulk balance check-in updates both `balance_snapshots` and `accounts.current_balance_cents`.
  - [ ] `PATCH /api/v1/accounts/{id}` (archive/include_in_net_worth) and `DELETE /api/v1/accounts/{id}` cascade cleanup.

---

### `T4` — Inbox Upload, Reparse, Parser Profiles & Transactions Bulk Edge-Case Tests
- **Depends on:** None (cleaner after `T1`)
- **Goal:** Cover the full document staging lifecycle and bulk transaction operations.
- **Files:** `backend/src/api/inbox.rs`, `backend/src/api/parsers.rs`, `backend/src/api/transactions.rs`, new integration module `inbox_parsers_tx_bulk.rs`
- **Checklist:**
  - [ ] Multipart `POST /api/v1/inbox/upload` (valid CSV + duplicate SHA-256 handling + invalid/empty file handling).
  - [ ] `PATCH /api/v1/inbox/{id}` account reassignment on staged & committed documents.
  - [ ] `POST /api/v1/inbox/{id}/reparse` (with custom CSV column mapping + `save_profile_name`, and `forced_document_kind` override) and `POST /api/v1/inbox/{id}/discard`.
  - [ ] `GET`/`POST`/`DELETE /api/v1/parsers` custom parser profile CRUD.
  - [ ] `POST /api/v1/transactions/bulk` (bulk category assignment, bulk transfer toggle, bulk delete) + `DELETE /api/v1/transactions/{id}` + invalid `search_regex` `400` + `limit`/`offset` pagination bounds.

---

### `T5` — AI Privacy Guardrails, Tool Handlers & Demo/Reports Tests
- **Depends on:** None (cleaner after `T1`)
- **Goal:** Regression-test privacy boundaries and the read-only AI tool layer + demo data seeding/wiping.
- **Files:** `backend/src/api/ai.rs`, `backend/src/services/ai/tools/handlers.rs`, `backend/src/services/demo.rs`, `backend/src/services/reports.rs`
- **Checklist:**
  - [ ] Assert `POST /api/v1/ai/assist-parse/{doc_id}` returns **`403 Forbidden`** for `w2` and `tax_return` documents when a cloud provider (e.g., Gemini) is active.
  - [ ] Unit/integration tests for key read-only AI tool handlers (`query_transactions`, `get_spending_breakdown`, `get_net_worth_summary`, `get_bills_status`, `get_tax_summary`) verifying exact integer-cent results and PII omission (`employee_name`, `last_four`, `raw_description`, `extracted_text`).
  - [ ] Test `POST /api/v1/integrations/demo/load` followed by `POST /api/v1/integrations/demo/clear` (idempotency and complete cleanup without deleting user/auth tables).

---

### `T6` — Backend Parser & Rules Edge-Case Unit Tests
- **Depends on:** None (100% independent, pure unit tests — <0.1s runtime)
- **Goal:** Harden pure Rust edge cases in parsers, rules, and date helpers.
- **Files:** `backend/src/date_util.rs`, `backend/src/rules/mod.rs`, `backend/src/parsers/detector.rs`, `backend/src/parsers/csv_parser.rs`
- **Checklist:**
  - [ ] Unit tests for `date_util.rs` (leap years Feb 29, Dec→Jan / Jan→Dec rollovers, 31-day clamping).
  - [ ] Unit tests for `CompiledRule::matches` covering `min_amount_cents`, `max_amount_cents`, `account_id` scoping, `match_field` (`merchant` vs `description` vs `any`), `is_active = 0`, and priority ordering.
  - [ ] Unit tests for `parsers/detector.rs` format detection (CSV vs OFX vs QFX vs PDF vs TXT, malformed headers, UTF-8 BOM).
  - [ ] Add `//!` module headers to `backend/src/parsers/pdf/tests.rs` and `backend/src/rules/tests.rs` documenting fixture conventions.

---

### Frontend Testing Levels (Reference)

| Level | Tooling | What It Runs | Speed & Tradeoffs | Tasks |
| --- | --- | --- | --- | --- |
| **Level 1 — Pure Logic Unit** | `Vitest` (Node) | Direct TS function calls (no DOM, no browser) | <1s; zero layout brittleness; highest ROI for financial math & reducers | `T7` |
| **Level 2 — Component** | `Vitest` + React Testing Library + `jsdom` | Mounts individual React components in memory with mocked `api.*` | 1–3s; tests form validation, modals, and interactive state without a real browser | `T10` |
| **Level 3 — End-to-End (E2E)** | `Playwright` (headless Chromium) | Real Rust backend + temp SQLite + real browser clicks & assertions | Seconds per test; heavier dependency; catches real full-stack wiring, cookie, and runtime crashes | `T11` |

---

### `T7` — Frontend Level 1: Vitest Unit Tests for Pure Logic Modules
- **Depends on:** None (100% independent, frontend-only)
- **Goal:** Add fast (<1s), browserless TypeScript unit tests covering the ~1,200 LOC of pure frontend business logic.
- **Files:**
  - `frontend/package.json` (add `vitest` devDependency + `"test": "vitest run"`, `"test:watch": "vitest"`)
  - `frontend/src/lib/__tests__/investmentProjections.test.ts`
  - `frontend/src/lib/__tests__/format.test.ts`
  - `frontend/src/lib/__tests__/navigationReducer.test.ts`
  - `frontend/src/components/bills/__tests__/types.test.ts`
  - `frontend/src/components/transactions/__tests__/filters.test.ts`
- **Checklist:**
  - [ ] Install `vitest` and configure lightweight `vitest.config.ts` (or extend `vite.config.ts`).
  - [ ] Test `investmentProjections.ts` (compounding math, inflation adjustment, contribution caps, retirement age edge cases, zero-return / zero-balance cases).
  - [ ] Test `format.ts` (`formatMoney` negative/zero/sign/cents, `shiftMonthKey` year boundaries, `formatMonthLabel`).
  - [ ] Test `navigationReducer.ts` (all tab transitions, drill-down intents, preserved Overview timeframe state, back-navigation).
  - [ ] Test `bills/types.ts` (`describeBillSchedule`, `normalizeFrequency`, `billFormToPayload` anchor/due-day clamping, `statusUrgencyRank`) and `transactions/filters.ts` (`createFilterStateFromIntent`, `txFilterReducer`, `hasActiveTxFilters`).
  - [ ] Extract & test shared client-side regex validation helper used by `BillPatternEditor.tsx` and `RulesTab.tsx` (`(?i)` / `(?-i)` handling, invalid syntax detection).

---

### `T8` — Add GitHub Actions CI & Optional Coverage Reporting
- **Depends on:** None (add frontend `npm test` step once `T7` lands)
- **Goal:** Automatically enforce tests, Clippy, TypeScript typecheck, and Vite production build on every push / PR.
- **Files:** `.github/workflows/ci.yml`
- **Checklist:**
  - [ ] Backend job: `cargo test`, `cargo clippy --all-targets -- -D warnings` (with Cargo cache).
  - [ ] Frontend job: `npm ci`, `npm run build` (and `npm test` once `T7` is complete).
  - [ ] Optional coverage workflow/script using `cargo-llvm-cov` (summary report in CI logs / job summary) so coverage trends are visible over time.

---

### `T9` — Refresh `README.md` Testing & Architecture Documentation
- **Depends on:** None (update incrementally as `T1`/`T7`/`T8` land)
- **Goal:** Bring `README.md` back in sync with the repository and document testing workflows clearly.
- **Files:** `README.md`
- **Checklist:**
  - [x] Update the migrations tree (`0001`–`0008`) and pages/features list (`Investments`, `Source Documents`, bill regex auto-generation, category budget normalization).
  - [x] Expand **Testing & Quality Checks** with targeted test commands (`cargo test --lib`, `cargo test --test integration_api <filter>`), parallelism controls (`-- --test-threads=N`), frontend test commands (after `T7`/`T10`/`T11`), and local CPU-friendly build guidance.
  - [x] Document how integration tests isolate SQLite state (`TempDir` + embedded migrations) and how to add a new test module.
- **Notes:** Frontend `npm test` / `npm run test:e2e` commands are currently noted as planned (referencing `T7`/`T10`/`T11`) so `README.md` stays accurate until Vitest and Playwright are installed.

---

### `T10` — Frontend Level 2: Component Tests (`Vitest` + React Testing Library)
- **Depends on:** `T7` (reuses Vitest setup)
- **Goal:** Verify complex interactive UI widgets in an in-memory DOM (`jsdom`) with mocked `api.*` calls — catching state, validation, and conditional-rendering regressions without spinning up a browser.
- **Files:**
  - `frontend/package.json` (add `@testing-library/react`, `@testing-library/user-event`, `@testing-library/jest-dom`, `jsdom`)
  - `frontend/src/test/setup.ts` (shared `jest-dom` matchers + cleanup)
  - `frontend/src/components/bills/__tests__/BillPatternEditor.test.tsx`
  - `frontend/src/pages/__tests__/DocumentsPage.deleteModal.test.tsx`
  - `frontend/src/components/transactions/__tests__/TransactionTable.test.tsx`
  - `frontend/src/components/rules/__tests__/BudgetsTab.test.tsx`
- **Checklist:**
  - [ ] Configure `jsdom` environment in Vitest for `*.test.tsx` files (keep pure `.test.ts` files on fast `node` environment).
  - [ ] Test `BillPatternEditor`: invalid regex disables save and shows error, `Contains` regex hint switches to `Regex` on click, transaction picker keeps selections across searches, `Generate Regex` applies generated pattern, hidden-transfer alert renders **Unmark Transfer** button.
  - [ ] Test `DocumentsPage` delete modal: unchecked defaults to `Delete File Only`, checking cascade updates button to `Delete File & N Records` and passes `{ deleteRecords: true }`.
  - [ ] Test `TransactionTable`: renders amber `No doc` badge on rows with `document_id === null`, indigo `Doc` link on linked rows, and fires `onFilterMissingDoc` on click.
  - [ ] Test `BudgetsTab` normalization controls (window/method/rounding/buffer changes trigger suggestion preview and selective apply).

---

### `T11` — Frontend Level 3: End-to-End Browser Smoke Tests (`Playwright`)
- **Depends on:** None (keep small and focused; best added once core UI stabilizes or alongside `T8` CI)
- **Goal:** Run a tiny, high-signal suite of real-browser smoke tests against a real temporary Rust server (`HOMEBUDGET_DATA_DIR=<tmp>`) to catch full-stack wiring, cookie/auth, upload, and runtime crash regressions.
- **Files:**
  - `frontend/playwright.config.ts` (caps workers via `workers: 2`, launches backend on an ephemeral port with isolated temp data dir)
  - `frontend/e2e/smoke.spec.ts`
  - `frontend/package.json` (add `@playwright/test` + `"test:e2e": "playwright test --workers=2"`)
- **Checklist:**
  - [ ] Configure Playwright `webServer` hook to start `backend/target/debug/homebudget` against a fresh temporary `HOMEBUDGET_DATA_DIR` with `HOMEBUDGET_FRONTEND_DIR=../frontend/dist` and `HOMEBUDGET_COOKIE_SECURE=false`.
  - [ ] Smoke test 1 — **First-run auth & navigation**: complete initial admin setup, verify session cookie persists across reload, and visit every primary tab without console errors or uncaught exceptions.
  - [ ] Smoke test 2 — **CSV upload → Staging → Commit → Transactions**: upload a sample CSV in Inbox, commit it, verify rows appear with `Doc` badges in Transactions, and delete the source document with cascade delete enabled.
  - [ ] Smoke test 3 — **Recurring bills regex auto-generate**: open a bill, pick two differently-named transactions in **Auto-generate from Transactions**, save regex, and verify bill status updates.
  - [ ] Document Playwright CPU cap (`--workers=2` wrapped with `taskset`/`nice`/`ionice` locally) and optional CI job in `.github/workflows/ci.yml`.
