# Future Settings Ideas

Check the boxes (`[x]`) next to any settings you want added to the **Settings** tab, and feel free to add notes underneath any item.

---

## 1. Backups, Export & Maintenance

- [ ] **One-click SQLite Database Backup** — download a clean, WAL-safe snapshot (via `VACUUM INTO`) directly from Settings.
- [ ] **Data Export (CSV / JSON)** — export transactions to CSV, or export accounts, categories, rules, and ledger data as a JSON bundle.
- [ ] **Archive ZIP Export** — download a ZIP bundle of all archived source documents from `data/archive`.
- [ ] **Storage Breakdown & DB Maintenance** — show SQLite DB file size, archive folder disk usage, counts by document type, and a manual SQLite integrity check / optimize button.

## 2. Profile & App Preferences

- [ ] **Edit Display Name / Profile** — update your display name after initial setup.
- [ ] **Theme Preference (Dark / Light / System)** — persist theme choice in app settings alongside the quick sidebar toggle.
- [ ] **Default Landing Tab & Overview Timeframe** — choose which tab opens on login and the default Overview window (`1M`, `3M`, `6M`, `YTD`, `12M`, `All`).
- [ ] **Date & Currency Formatting** — toggle date display (`YYYY-MM-DD` vs. `MM/DD/YYYY`) and locale/currency formatting.
- [ ] **Privacy / Hide Balances Mode** — toggle to blur/mask dollar figures across the app (plus a quick toggle in the sidebar/header for screen-sharing).
- [ ] **Sidebar Tab Visibility** — show or hide individual tabs on the left sidebar.

## 3. Home, Property & Tax Defaults

- [ ] **Property Profile** — store home purchase price, purchase date, and linked Home asset account to power home equity and cost-basis calculations.
- [ ] **Tax & IRS Limit Defaults** — save default filing status (`Single`, `Married Filing Jointly`, `Head of Household`) and HSA coverage tier (`Self-Only` vs. `Family`) so the Taxes tab highlights the exact IRS targets.

## 4. Ingestion, Watched Folder & Rules Controls

- [ ] **Watched Folder Polling Controls** — pause/resume automatic inbox scanning and adjust the poll interval from the UI (currently env-var only).
- [ ] **Failed Inbox Files (`inbox/_errors`) Viewer** — inspect files that failed watched-folder ingestion, with options to retry or clear them.
- [ ] **Staging Commit Defaults** — configure default checkbox states for "Record balance snapshot on commit" and "Create deposit transaction on paystub commit."
- [ ] **Re-run Rules Across Ledger** — trigger rule re-application over existing transactions directly from Settings.
- [ ] **Dismissed Bill Suggestions Manager** — view and restore previously dismissed recurring-bill discovery candidates.

## 5. Security & Sessions

- [ ] **Active Sessions Manager** — list active login sessions and sign out all other devices.
- [ ] **Configurable Session Lifetime** — change cookie/session expiration (currently hardcoded to 30 days).
- [ ] **API Token Scopes & Expiration** — optional expiration date and read-only scope selection when creating Home Assistant / script tokens.

## 6. AI Assistant Behavior & Privacy Guardrails

- [ ] **Persist "Auto-navigate UI" Preference** — remember whether the AI assistant auto-navigates pages between reloads.
- [ ] **Per-Feature AI Toggles** — independently enable/disable AI for Chat Assistant, Overview Insights, Rule Suggestions, and PDF Assist.
- [ ] **Cloud AI Document Blocklist** — choose which document types are strictly local-only (extending the current W-2 / Form 1040 block to optional Paystubs or Mortgage statements).

## 7. Notifications & Homelab Webhooks

- [ ] **Webhook / Push Alerts** — configure a webhook target (Home Assistant webhook, ntfy, Discord, or Pushover) with event toggles for:
  - [ ] New file staged from watched inbox folder
  - [ ] Upcoming or overdue recurring bills
  - [ ] Bill amount drift anomaly detected
  - [ ] Category monthly budget threshold exceeded (e.g., 80% / 100%)
- [ ] **Home Assistant Sensor Customization** — choose additional fields (such as mortgage balance, escrow balance, or budget utilization) to include in `/api/v1/integrations/home-assistant/summary`.
