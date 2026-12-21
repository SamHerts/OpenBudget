# HomeBudget Issues

Project review from 2026-12-18. Baseline at that point: `cargo clippy --all-targets` clean, `tsc --noEmit` clean, `npm audit` clean, 67/67 backend tests passing.

Priority: **P0** = fix first · **P1** = should fix · **P2** = improvement.
Items marked *(WIP)* are in uncommitted work as of the review.

---

## 1. Correctness (absolute priority)

### P0

- [x] **C1. Credit-card refunds/payments recorded as expenses; transaction lines mistaken for section headers**
  - `backend/src/parsers/pdf/statements.rs:300-317`: a signed amount (`-25.00`, `(25.00)`) is only flipped positive inside a `Credit` section. Card statements start in the `Expense` section, so single-list statements keep refunds and payments negative. Spending is inflated and transfers are missed. The WIP `lower == "purchase"` header pushes more lines down this path.
  - `statements.rs:253-274`: header checks (`contains("purchases")`, `"debits"`, `"withdrawals"`, `"fees charged"`) run before the transaction regex. So `11/24 Interest Charge on Purchases 12.34` or `11/02 POS DEBITS ... 9.99` changes the section and the transaction is dropped.
  - Fix: for credit cards, an explicit `-`/parentheses amount without a CR/DR suffix means credit, whatever the section. Try `TWO_COL_TX_RE`/`SINGLE_COL_TX_RE` before the header checks.
  - **Done 2026-12-18:** transaction regexes now run before header detection (balance-line skips still run first); signed card amounts are credits. Test: `parsers::pdf::tests::test_credit_card_single_list_credits_and_header_like_descriptions`.

- [x] **C2. Double-commit race inserts duplicate records**
  - `backend/src/services/ingestion.rs:989-1083`: the `status == "committed"` check runs before `pool.begin()`, and the final `UPDATE documents` has no status guard. A double-click inserts paystubs, W-2s, tax returns and mortgage statements twice (transactions are saved by the dedup lookup).
  - Fix: inside the transaction, `UPDATE documents ... WHERE id=? AND status <> 'committed'`, check `rows_affected() == 1`, roll back otherwise.
  - **Done 2026-12-18:** the claim is the transaction's first write, so it takes the SQLite write lock. Test: `documents_mortgages::test_concurrent_commit_of_same_document_is_rejected_once` (4 parallel commits on a multi-thread runtime; verified it fails without the guard).

- [x] **C3. Bill matching drift: bills can silently stop matching** *(WIP)*
  - `backend/src/api/bills.rs:241-255`: switching `vendor_match_type` to `regex` without a new pattern re-validates the old literal as a regex. `Google *fi` compiles but no longer matches `GOOGLE *FI`.
  - `update_bill` stores an empty `vendor_pattern` as-is; `insert_bill` falls back to the bill name. `BillMatcher::from_bill` then returns `None` (status engine matches nothing), while ingestion uses `from_bill_with_name_fallback`.
  - `backend/src/services/analytics/bills.rs:744-761`: the credit-offset matcher still uses `LIKE '%pattern%'` and ignores `is_excluded = 0`, so excluded credits reduce a bill's net.
  - Existing patterns containing `_` or `%` used to act as `LIKE` wildcards and are now literal (note for migration/UX).
  - Fix: escape the old pattern (`regex::escape`) when switching to regex without a new one; apply the name fallback on update; use one matcher constructor everywhere, including credit offsets.
  - **Done 2026-12-18:**
    - `BillVendorMatcher::from_bill` is now the single constructor and always applies the name fallback; `from_bill_with_name_fallback` was removed.
    - `update_bill`: an empty pattern falls back to the bill name, escaped for regex bills (new `default_bill_pattern`, also used on create). Switching to regex without a pattern converts the literal (`literal_pattern_to_regex`: escaped, with `^…`/`^…$` for starts_with/exact). Switching away from regex without a pattern returns 400. An empty `name` returns 400.
    - The credit-offset match uses the in-memory `contains` matcher and filters `is_excluded = 0`.
    - No bills in the local DB used `%`, `_` or empty patterns, so the LIKE→literal change didn't affect existing data.
    - Tests: `bills::test_bill_pattern_edits_preserve_matching_and_offsets_respect_exclusions`, `bill_patterns::tests::literal_to_regex_conversion_preserves_match_semantics`.

### P1

- [x] **C4. Merchant refunds counted as income**: `backend/src/services/analytics/overview.rs:31-41, 165-176`. Any positive non-transfer amount was income, and category spending only summed negatives.
  - **Done 2026-12-18:**
    - New `services/analytics/cashflow.rs` holds the single rule as SQL fragments (`INCOME_CENTS`, `SPENDING_CENTS`, `IS_SPENDING`, `CATEGORY_JOIN`) plus a Rust twin (`split_income_spending`) for in-memory regex paths.
    - Rule: a positive amount in an `expense`-kind category other than `Uncategorized` is a refund and nets against spending. Positive amounts that are uncategorized (NULL or `Uncategorized`) stay income, because in real data that bucket mixes genuine income (IRS refund, Robinhood credits, 401(k) distributions, P2P) with card credits.
    - Applied to: all Overview totals, previous-period comparison, monthly trends, custom ranges, category breakdown and top merchants (categories and merchants that net ≤ 0 are left out of the lists); Transactions summary `by_month` / `by_category` / `by_merchant` (SQL and regex paths); budget normalization (net per month, clamped at 0).
    - Left sign-based on purpose: Transactions page/summary **Inflow** / **Outflow** totals and the AI tools' `inflow`/`outflow` fields (named as raw cash flow).
    - Effect on local data: 2025 income −$1,851 and spending −$1,851; 2026 income −$6,943 and spending −$6,943. Net savings is unchanged.
    - Tests: `dashboard::test_overview_nets_refunds_against_spending`, `cashflow::tests::refunds_in_expense_categories_net_against_spending`.
    - Follow-up: the Overview "Spending" drill-down to Transactions (outflow filter) won't list the refunds that reduced the total.
- [x] **C5. "Today" mixes UTC and local time**: `ingestion.rs:812-820` (`commit_bill` `paid_date` / default `billing_month`) and `api/accounts.rs:80,166` use `Utc::now()`; the bills engine uses `Local::now()`. US evenings record tomorrow (or next month on the last day). Fix: one `date_util::today()` helper using local time.
  - **Done 2026-12-18:**
    - New `date_util::{today, today_str, current_ym, current_year}` (local time) replace every calendar use of `Utc::now()`: commit paid/billing dates, check-ins, manual snapshots, paystub/report/investment years, AI "today", timeframes, parser fallbacks, demo data. Bills discovery SQL uses `date('now', 'localtime', …)`. The duplicate local-month helpers in `analytics/mod.rs` and `categories.rs` now call `current_ym`.
    - Still UTC on purpose: session expiry/last-seen timestamps (instants) and the archive folder name.
    - Docker: added `tzdata` to the runtime image and `TZ: "America/New_York"` to `docker-compose.yml` (without both, "local" is UTC in the container). Documented `TZ` in the README env table.
- [x] **C6. Staged bills can attach to the wrong recurring bill**: `ingestion.rs:366-380`. The reverse `vendor_pattern.contains(vendor_l)` check runs for `exact`/`starts_with`, and the query has no `ORDER BY`; `"AT"` matches `"WATER DEPT"`. Fix: minimum length, only for `contains`, prefer the longest match.
  - **Done 2026-12-18:** new pure `bill_patterns::best_bill_match_for_vendor`. A forward match beats a reverse match, and the longest pattern wins. Reverse matching needs a whole-word hit of at least 3 characters and only applies to `contains` bills. Equally good matches on different bills return `None`, leaving the choice to the review pane. An existing `matched_bill_id` is never cleared. Test: `bill_patterns::tests::staged_bill_matching_prefers_specific_and_rejects_substring_noise`.
- [x] **C7. Duplicate `parse_ym` with different rules** *(WIP)*: `date_util.rs:30` requires a two-digit month; `analytics/timeframes.rs:11` accepts `2025-1`. Fix: one implementation, with a wrapper that returns `AppError`.
  - **Done 2026-12-18:** `date_util::parse_ym` is the single parser (4-digit year, 1–2 digit month, digits only, bounds-checked). `analytics::timeframes::parse_ym` is now a wrapper returning `AppError::BadRequest`, and `ym_string` is an alias of `date_util::format_ym`. Test: `date_util::tests::parse_ym_accepts_padded_and_unpadded_months_only`.
- [x] **C8. Reimport re-parse failure leaves the document half-reset** *(WIP)*: if the re-parse fails after the delete transaction commits, the records are gone but the document stays staged with its old payload. Fix: re-parse before deleting, or mark the document failed.
  - **Done 2026-12-18:** `reparse_document` was split into `reparse_payload` (parse + enrich, no writes) and `write_reparsed_payload`. Reimport now parses first, then deletes the old records and writes the new staged payload in one transaction. `enrich_parsed_document` takes `exclude_document_id` so the re-staged rows aren't flagged as duplicates of the rows they replace. `committed_at` is cleared on re-stage. Test: `documents_mortgages::test_reimport_is_atomic_and_does_not_self_flag_duplicates` (covers both the failure and success paths).
- [x] **C9. Unvalidated snapshot dates can panic Net Worth views**: `api/accounts.rs:247-273` stores `snapshot_date` unchecked; `analytics/net_worth.rs:39` and `services/investments.rs:1649` slice `[..7]`, which panics on a multibyte value. Fix: parse with `NaiveDate` on write.
  - **Done 2026-12-18:**
    - Write validation (`date_util::normalize_iso_date`) on manual snapshots, bulk check-in, the commit-time balance snapshot, and `upsert_investment_statement_tx` (all investment statement writes). Invalid dates return 400.
    - Read paths use the char-boundary-safe `date_util::ym_prefix` instead of `[..7]` (`net_worth.rs`, `investments.rs` ×2, `timeframes.rs`).
    - Also fixed the same panic class in `parsers::parse_date_flexible` (`&s[..10]` on CSV date cells).
    - The local DB has no malformed dates.
    - Tests: `auth_ledger::test_snapshot_dates_validated_and_malformed_rows_do_not_panic`, `date_util::tests::date_helpers_reject_malformed_values_without_panicking`.
- [x] **C11. Statement transactions imported with the wrong year**: in local data, every transaction from `Chase-Statement-2026-11-28.pdf` (generic "Deterministic PDF Statement Layout Parser") was dated **2027**-10/11.
  - Cause: `detect_year_from_text` (`parsers/pdf/mod.rs`) takes the most frequent 4-digit year in the first 80 lines. That statement's head has "December 2026" once and "changes effective 02/01/2027" once, and the tie was broken by `HashMap` iteration order (random per run). Nothing tied row dates to the closing date.
  - **Done 2026-12-18:**
    - `detect_year_from_text` is deterministic (ties go to the later year) and ignores years after the current year when any other year is present.
    - New shared `resolve_statement_row_date`: yearless rows (`11/05`, `Nov 05`) take the closing date's year, rolling back a year if they'd land >15 days after closing; explicit years are kept. It replaces UWCU Visa's `resolve_billing_cycle_mmdd` (same semantics, now also handles `Mon DD` and Feb 29) and is used by the generic statement parser. Amex (`MM/DD/YY`) and UWCU checking (ISO) already carry years.
    - Verified against the archived PDF: 31 rows, 2026-10-27…2026-11-26, purchases $1,420.23 and credits $2,547.63 (match the statement summary).
    - Scan of local data: this is the only document with rows outside its statement window.
    - Tests: `test_detect_year_is_deterministic_and_ignores_future_notices`, `test_resolve_statement_row_date_anchors_to_closing_date`, `test_generic_statement_rows_take_year_from_closing_date`.
  - [x] **Data fix still needed:** reimport `Chase-Statement-2026-11-28.pdf` (Documents → Reimport, then commit) so its 31 stored rows get 2026 dates.
- [ ] **C10. Migration 0009 adds unused schema** *(WIP)*: `budget_overrides` and rollover columns are written but never read by any budget calculation (`overview.rs:165-197`). Turning rollover on does nothing. Finish the feature or hold the migration back. (0008/0009 are otherwise safe for existing data.)
  - **Rollover done 2026-12-19:** `services/budgets.rs` computes the carry (`rollover_carry_in`, unit-tested) for the new Budgets page (`/api/v1/budgets/month`) and the single-month Overview budgets. Enabling rollover without a start month starts it in the current month. Test: `budgets::test_budget_month_with_rollover`.
  - **Still open:** `budget_overrides` (per-month budget changes) is still unread; the overrides UI was deferred.

---

## 2. Security

### P0

- [ ] **S1. Stored XSS through document preview**: `backend/src/services/ingestion.rs:101`, `backend/src/api/inbox.rs:517-539`. The MIME type is guessed from the uploaded filename and served `inline` on the SPA's origin, with no `nosniff`/CSP. An uploaded `.html`/`.svg` can mint API tokens or wipe data when previewed. Fix: allowlist preview types (pdf, csv, ofx, images); otherwise `application/octet-stream` + `attachment`; add `X-Content-Type-Options: nosniff` and `Content-Security-Policy: sandbox`.
- [ ] **S2. CSRF on bodyless and multipart POSTs**: `/integrations/demo/clear` (wipes financial data), `/inbox/{id}/reimport`, `/discard`, `/reparse-all`, `/scan-folder`, `/demo/load`, `/logout`, `/inbox/upload`. `SameSite=Lax` doesn't block same-site siblings (other NAS apps). Fix: `SameSite=Strict`, or require a custom header / `Origin` check on non-GET routes.
- [ ] **S3. No login rate limit; Argon2 blocks the async runtime**: `api/auth.rs:139-149`, `auth.rs:36-43`. Unknown usernames return instantly, so timing reveals which usernames exist. Fix: `spawn_blocking` behind a semaphore, dummy-hash verify for missing users, per-IP/per-username backoff.

### P1

- [ ] **S4. Internal error text returned to clients**: `backend/src/error.rs:56-58` (also `inbox.rs:471,520`, `ai.rs:132`). Leaks paths, `pdftotext` stderr and provider errors. Fix: log details, return a generic message.
- [ ] **S5. Gemini API key can reach the logs**: `services/ai/gemini.rs:461-474, 797`. The key is in the `?key=` query string and reqwest errors include the URL. Fix: `x-goog-api-key` header, or `e.without_url()`.
- [ ] **S6. Sessions survive a password change; expired sessions never removed**: `api/auth.rs:186-190`. Fix: delete the user's other sessions on password change; clean up expired rows periodically.
- [ ] **S7. `HOMEBUDGET_COOKIE_SECURE` defaults to false**: `config.rs:38-40`. Fix: default true or derive from `X-Forwarded-Proto`.
- [ ] **S8. Setup race on first boot**: `api/auth.rs:80-114`. The count check and insert are separate. Fix: `INSERT ... WHERE NOT EXISTS (SELECT 1 FROM users)` and check `rows_affected`.
- [ ] **S9. API token scopes stored but never enforced**: only matters if `IntegrationAuth` is used on more routes.

---

## 3. Performance

- [ ] **P1-1. Bills/overview load the whole expense history** *(WIP)*: `services/analytics/bills.rs:316-327, 437`. `load_expense_ledger_rows` pulls every outflow on each `/bills`, overview (`overview.rs:332`) and AI-tool call. Fix: limit by date (viewed month minus ~25 months).
- [ ] **P1-2. N+1 `bill_payments` query per bill**: `bills.rs:449`. Fix: one batched query.
- [ ] **P2-1. Dockerfile rebuilds all Rust dependencies on every source change**: add a dependency-only layer or cargo-chef.

---

## 4. Frontend

### P1

- [ ] **F1. Inbox reimport race** *(WIP)*: `frontend/src/pages/InboxPage.tsx:434-443`. `setFilterStatus('staged')` then `await loadAll()` with the stale filter, while the effect (line 176) fires a second load. The reimported document may not open, the wrong list may show under "staged", and failures are unhandled. Fix: let the effect reload; add the `loadSeqRef` guard used by Transactions/Documents.
- [ ] **F2. No 401/session-expiry handling**: `lib/api.ts:124-133`, `App.tsx:134-139`. An expired session leaves "Unauthorized" banners and never returns to login; `authStatus()` has no catch (spinner forever at `App.tsx:227`); `handleLogout` doesn't clear state if `logout()` throws. Fix: central `onUnauthorized` in `request()`; error+retry on startup.
- [ ] **F3. Out-of-order fetch responses on most pages**: only 3/17 API-using files guard stale responses. `DashboardPage.tsx:98-113,138`, `PaystubsPage.tsx:83-91`, Taxes, NetWorth, Investments, Bills, Settings. Fix: a shared `useAsync`/seq-guard hook (or TanStack Query).
- [ ] **F4. Bill pattern editor validates with JS regex rules, backend uses Rust** *(WIP)*: `components/bills/BillPatternEditor.tsx:46-65`. Rejects valid Rust syntax (`(?P<name>…)`, `(?i:…)`, `\A`/`\z`); accepts lookarounds Rust rejects, and a stale preview keeps Save enabled. Fix: the server preview's `valid` is authoritative; disable Save while it loads.

### P2

- [ ] **F5. "Added" column shows the UTC date** *(WIP)*: `components/inbox/DocumentQueue.tsx:213` (`created_at.slice(0,10)`).
- [ ] **F6. Wrong empty-state text on search miss** *(WIP)*: `DocumentQueue.tsx:175-180`.
- [ ] **F7. Regex toggle counts as an active filter with an empty search** *(WIP)*: `components/transactions/filters.ts:102`. Use `filters.searchRegex && !!filters.search`.
- [ ] **F8. Oversized components / duplicated flows**: InvestmentsPage (1430 LOC), DocumentsPage (1314), MortgagePage (1084), BillsPage (1061), RetirementProjectionSection (1012). Documents and Inbox each have their own copy of the reimport confirm/notice flow; extract a `useDocumentActions` hook.
- [ ] **F9. Accessibility**: `dashboard/TimeframeBreakdownTable.tsx:58-60` clickable `<tr>` without keyboard support; no `aria-label` on the search input (`DocumentQueue.tsx:145`) or the regex toggle (`TransactionFilterBar.tsx:48`, also needs `aria-pressed`); icon-only dismiss buttons (`DocumentsPage.tsx:462`).

---

## 5. Tooling & Process

- [ ] **T1. No CI**: add a GitHub Actions workflow running `cargo clippy -- -D warnings`, `cargo test` and `tsc --noEmit`.
- [ ] **T2. No ESLint**: add ESLint + `eslint-plugin-react-hooks` (`InboxPage.tsx:177` already has a disable comment for a linter that isn't installed).
- [ ] **T3. No frontend tests**: add Vitest for `lib/format.ts`, `components/bills/types.ts`, `lib/investmentProjections.ts`, `components/transactions/filters.ts`, and the local regex helpers.
- [ ] **T4. Backend test refactor**: see `Test_Refactor.md`.
- [ ] **T5. Code never run through `rustfmt`**: `cargo fmt --check` reports diffs in nearly every backend file (mostly import ordering). Run `cargo fmt` as one standalone formatting-only commit, then enforce it in CI.
