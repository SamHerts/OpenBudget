import type { OverviewTimeframe } from './navigation';

export interface User {
  id: string;
  username: string;
  display_name: string;
  created_at: string;
}

export interface AuthStatus {
  needs_setup: boolean;
  authenticated: boolean;
  user: User | null;
}

export interface ApiTokenRow {
  id: string;
  user_id: string;
  name: string;
  token_prefix: string;
  scopes: string;
  last_used_at: string | null;
  created_at: string;
}

export interface CreateTokenResponse {
  id: string;
  name: string;
  token_prefix: string;
  raw_token: string;
  scopes: string;
}

export interface SystemInfo {
  version: string;
  data_dir: string;
  inbox_dir: string;
  archive_dir: string;
  db_path: string;
  watch_interval_secs: number;
  pdftotext_available: boolean;
  document_count: number;
  transaction_count: number;
}

export type AccountType =
  | 'checking'
  | 'savings'
  | 'credit_card'
  | 'investment'
  | 'retirement'
  | 'hsa'
  | 'asset'
  | 'loan'
  | 'mortgage';

export interface Account {
  id: string;
  name: string;
  institution: string;
  account_type: AccountType;
  account_class: 'asset' | 'liability';
  last_four: string | null;
  currency: string;
  current_balance_cents: number;
  balance_updated_at: string | null;
  include_in_net_worth: number;
  /** Whether this account's own income and spending count toward cash flow. */
  include_in_cash_flow: number;
  is_archived: number;
  notes: string;
  provider_type: string;
  external_account_id: string | null;
  created_at: string;
  updated_at: string;
}

export interface BalanceSnapshot {
  id: string;
  account_id: string;
  snapshot_date: string;
  balance_cents: number;
  source: string;
  document_id: string | null;
  notes: string;
  created_at: string;
}

export interface Category {
  id: string;
  name: string;
  kind: 'expense' | 'income' | 'transfer' | 'savings';
  color: string;
  icon: string;
  monthly_budget_cents: number | null;
  rollover_enabled: number;
  rollover_start_month: string | null;
  rollover_carry_negative: number;
  rollover_cap_cents: number | null;
  sort_order: number;
  is_system: number;
  created_at: string;
}

export type BudgetNormalizeMethod = 'average' | 'median';

export interface BudgetCategoryMonth {
  category_id: string;
  category_name: string;
  color: string;
  monthly_budget_cents: number | null;
  rollover_in_cents: number;
  available_cents: number | null;
  spent_cents: number;
  transaction_count: number;
  remaining_cents: number | null;
  avg_prior_cents: number;
  /** Aligned with BudgetMonthResponse.history_months. */
  history_cents: number[];
  rollover_enabled: boolean;
  rollover_start_month: string | null;
  rollover_carry_negative: boolean;
  rollover_cap_cents: number | null;
  is_system: boolean;
}

export interface BudgetMonthResponse {
  month: string;
  is_current_month: boolean;
  is_future_month: boolean;
  days_in_month: number;
  days_elapsed: number;
  history_months: string[];
  total_budget_cents: number;
  total_available_cents: number;
  total_rollover_cents: number;
  budgeted_spent_cents: number;
  unbudgeted_spent_cents: number;
  uncategorized_spent_cents: number;
  total_spent_cents: number;
  income_cents: number;
  avg_prior_income_cents: number;
  avg_prior_spent_cents: number;
  categories: BudgetCategoryMonth[];
}

export interface CategoryBudgetSuggestion {
  category_id: string;
  category_name: string;
  current_budget_cents: number | null;
  suggested_budget_cents: number | null;
  avg_monthly_cents: number;
  median_monthly_cents: number;
  min_monthly_cents: number;
  max_monthly_cents: number;
  latest_month_cents: number;
  total_spent_cents: number;
  months_evaluated: number;
  months_with_spend: number;
}

export interface BudgetSuggestionsResponse {
  months_requested: number;
  months_evaluated: number;
  method: BudgetNormalizeMethod;
  round_to_cents: number;
  buffer_pct: number;
  window_start_month: string | null;
  window_end_month: string | null;
  suggestions: CategoryBudgetSuggestion[];
}

export interface NormalizeBudgetsPayload {
  category_ids?: string[];
  months?: number;
  method?: BudgetNormalizeMethod;
  round_to_cents?: number;
  buffer_pct?: number;
}

export interface NormalizeBudgetsResponse {
  updated_count: number;
  months_evaluated: number;
  window_start_month: string | null;
  window_end_month: string | null;
  categories: Category[];
}

export type TransferKind =
  | 'internal'
  | 'card_payment'
  | 'loan_payment'
  | 'contribution'
  | 'withdrawal'
  /** Loan proceeds moved into an account, e.g. a margin loan drawn into cash. */
  | 'borrowing';

/** One movement of money between two accounts; either leg may lack a ledger row. */
export interface Transfer {
  id: string;
  from_account_id: string;
  from_account_name: string;
  to_account_id: string;
  to_account_name: string;
  amount_cents: number;
  transfer_date: string;
  kind: TransferKind;
  from_tx_id: string | null;
  to_tx_id: string | null;
  match_source: 'auto' | 'manual';
  notes: string;
  created_at: string;
}

export interface TransferCandidate {
  id: string;
  account_id: string;
  account_name: string;
  tx_date: string;
  merchant: string;
  amount_cents: number;
  is_transfer: number;
  day_distance: number;
}

export interface TransferMatchSummary {
  linked: number;
  ambiguous: number;
}

export interface TransactionExpanded {
  id: string;
  account_id: string;
  account_name: string;
  account_type: string;
  tx_date: string;
  post_date: string | null;
  merchant: string;
  raw_description: string;
  amount_cents: number;
  category_id: string | null;
  category_name: string | null;
  category_color: string | null;
  is_transfer: number;
  /** Set when this row is a leg of a linked transfer. */
  transfer_id: string | null;
  transfer_kind: TransferKind | null;
  /** The account on the other side of the transfer. */
  transfer_counterparty_account_id: string | null;
  transfer_counterparty_account_name: string | null;
  /** The other leg's transaction, when that account has one. */
  transfer_counterpart_tx_id: string | null;
  /** Set on a mortgage payment matched to its statement: principal counts as Saved/Invested. */
  mortgage_principal_cents: number | null;
  mortgage_interest_cents: number | null;
  mortgage_escrow_cents: number | null;
  is_pending: number;
  is_excluded: number;
  notes: string;
  tags_json: string;
  document_id: string | null;
  document_filename: string | null;
  bill_id: string | null;
  created_at: string;
}

export interface SimilarTxMatchSummary {
  merchant_pattern: string;
  matching_ids: string[];
  uncategorized_ids: string[];
  other_count: number;
  uncategorized_count: number;
}

export interface UpdateTransactionResponse extends TransactionExpanded {
  similar_applied_count: number;
  similar_matches: SimilarTxMatchSummary | null;
}

export interface TransactionsPage {
  items: TransactionExpanded[];
  total: number;
  total_inflow_cents: number;
  total_outflow_cents: number;
  missing_document_count: number;
}

export interface TransactionMonthlyBucket {
  month: string;
  income_cents: number;
  spending_cents: number;
  net_cents: number;
  count: number;
}

export interface TransactionCategoryBucket {
  category_id: string | null;
  category_name: string;
  color: string;
  spent_cents: number;
  income_cents: number;
  net_cents: number;
  count: number;
}

export interface TransactionMerchantBucket {
  merchant: string;
  spent_cents: number;
  income_cents: number;
  net_cents: number;
  count: number;
}

export interface TransactionsSummaryResponse {
  total: number;
  total_inflow_cents: number;
  total_outflow_cents: number;
  by_month: TransactionMonthlyBucket[];
  by_category: TransactionCategoryBucket[];
  by_merchant: TransactionMerchantBucket[];
}

export type TransactionSortBy = 'date_desc' | 'date_asc' | 'amount_desc' | 'amount_asc';
export type TransactionChartMode = 'none' | 'monthly' | 'category' | 'merchant';

export interface MortgageStatement {
  id: string;
  account_id: string | null;
  statement_date: string;
  due_date: string | null;
  servicer: string;
  loan_number_last_four: string | null;
  unpaid_principal_cents: number;
  escrow_balance_cents: number;
  interest_rate_millipct: number;
  payment_due_cents: number;
  principal_due_cents: number;
  interest_due_cents: number;
  escrow_due_cents: number;
  ytd_principal_cents: number;
  ytd_interest_cents: number;
  ytd_escrow_cents: number;
  document_id: string | null;
  notes: string;
  created_at: string;
}

export interface MortgageOverview {
  statements: MortgageStatement[];
  latest: MortgageStatement | null;
  principal_share_pct: number;
  interest_share_pct: number;
}

export interface W2Form {
  id: string;
  tax_year: number;
  employer: string;
  employee_name: string;
  box1_wages_cents: number;
  box2_fed_tax_cents: number;
  box3_ss_wages_cents: number;
  box4_ss_tax_cents: number;
  box5_medicare_wages_cents: number;
  box6_medicare_tax_cents: number;
  box12_401k_trad_cents: number;
  box12_401k_roth_cents: number;
  box12_hsa_cents: number;
  box12_health_cents: number;
  box16_state_wages_cents: number;
  box17_state_tax_cents: number;
  state_code: string;
  document_id: string | null;
  notes: string;
  created_at: string;
}

export interface TaxReturn {
  id: string;
  tax_year: number;
  filing_status: string;
  total_income_cents: number;
  agi_cents: number;
  deduction_type: string;
  deduction_cents: number;
  taxable_income_cents: number;
  total_tax_cents: number;
  total_payments_cents: number;
  refund_cents: number;
  amount_owed_cents: number;
  state_tax_cents: number;
  document_id: string | null;
  notes: string;
  created_at: string;
}

export interface TaxReturnView extends TaxReturn {
  effective_tax_rate_pct: number;
}

export interface YearlyTaxReconciliation {
  tax_year: number;
  w2_count: number;
  w2_wages_cents: number;
  w2_fed_withheld_cents: number;
  w2_401k_total_cents: number;
  w2_hsa_cents: number;
  paystub_count: number;
  paystub_gross_cents: number;
  paystub_fed_withheld_cents: number;
  paystub_401k_cents: number;
  paystub_hsa_cents: number;
  mortgage_ytd_interest_cents: number;
  irs_401k_limit_cents: number;
  irs_hsa_family_limit_cents: number;
  irs_hsa_self_limit_cents: number;
}

export interface TaxesOverviewResponse {
  returns: TaxReturnView[];
  w2s: W2Form[];
  reconciliation: YearlyTaxReconciliation[];
  retirement_withdrawals: RetirementWithdrawal[];
}

export interface CategorizationRule {
  id: string;
  name: string;
  priority: number;
  match_field: string;
  match_type: 'contains' | 'starts_with' | 'exact' | 'regex';
  match_pattern: string;
  account_id: string | null;
  min_amount_cents: number | null;
  max_amount_cents: number | null;
  set_category_id: string | null;
  set_merchant: string | null;
  set_is_transfer: number | null;
  is_active: number;
  created_at: string;
}

export interface ClassificationAlternative {
  category_id: string;
  category_name: string;
  category_color: string;
  score: number;
}

export interface ClassificationResult {
  category_id: string | null;
  category_name: string | null;
  category_color: string | null;
  is_transfer: boolean;
  confidence: number;
  reason: string;
  alternatives: ClassificationAlternative[];
}

export interface Paystub {
  id: string;
  pay_date: string;
  period_start: string | null;
  period_end: string | null;
  employer: string;
  gross_pay_cents: number;
  net_pay_cents: number;
  federal_tax_cents: number;
  state_tax_cents: number;
  fica_tax_cents: number;
  medicare_tax_cents: number;
  retirement_401k_cents: number;
  hsa_cents: number;
  health_insurance_cents: number;
  other_pretax_cents: number;
  post_tax_deductions_cents: number;
  employer_match_cents: number;
  line_items_json: string;
  deposit_account_id: string | null;
  retirement_account_id: string | null;
  hsa_account_id: string | null;
  document_id: string | null;
  notes: string;
  created_at: string;
}

export interface PaystubYtdSummary {
  year: number;
  paystub_count: number;
  gross_pay_cents: number;
  net_pay_cents: number;
  total_taxes_cents: number;
  federal_tax_cents: number;
  state_tax_cents: number;
  fica_tax_cents: number;
  medicare_tax_cents: number;
  retirement_401k_cents: number;
  hsa_cents: number;
  health_insurance_cents: number;
  other_pretax_cents: number;
  post_tax_deductions_cents: number;
  employer_match_cents: number;
  effective_tax_rate_pct: number;
  take_home_rate_pct: number;
}

export type BillVendorMatchType = 'contains' | 'starts_with' | 'exact' | 'regex';

export interface RecurringBill {
  id: string;
  name: string;
  vendor_pattern: string;
  vendor_match_type: BillVendorMatchType;
  category_id: string | null;
  account_id: string | null;
  expected_amount_cents: number;
  offset_cents: number;
  offset_pattern: string;
  offset_label: string;
  frequency: string;
  due_day: number;
  autopay: number;
  is_active: number;
  notes: string;
  created_at: string;
  anchor_date: string | null;
}

export type BillFrequency = 'weekly' | 'biweekly' | 'monthly' | 'quarterly' | 'semiannual' | 'annual';

export type BillStatus = 'paid' | 'upcoming' | 'overdue' | 'awaiting' | 'not_due';

export interface BillStatusItem {
  bill: RecurringBill;
  category_name: string | null;
  account_name: string | null;
  due_date: string;
  status: BillStatus;
  status_detail: string;
  is_due_in_period: boolean;
  cycle_paid: boolean;
  occurrences_in_period: number;
  paid_occurrences: number;
  due_dates: string[];
  next_due_date: string | null;
  days_until_due: number;
  actual_amount_cents: number;
  paid_amount_cents: number;
  offset_amount_cents: number;
  offset_matched: boolean;
  net_amount_cents: number;
  monthly_equivalent_cents: number;
  paid_date: string | null;
  last_paid_date: string | null;
  avg_6m_cents: number | null;
  drift_pct: number | null;
  is_anomaly: boolean;
  payment_id: string | null;
  manual_payment_id: string | null;
  data_through: string | null;
  typical_day: number | null;
  due_day_mismatch: boolean;
  effective_anchor_date: string | null;
}

export interface BillSampleTx {
  tx_date: string;
  merchant: string;
  amount_cents: number;
}

export interface DiscoveredBillCandidate {
  fingerprint: string;
  suggested_name: string;
  vendor_pattern: string;
  vendor_match_type: BillVendorMatchType;
  expected_amount_cents: number;
  offset_cents: number;
  offset_pattern: string;
  offset_label: string;
  avg_amount_cents: number;
  min_amount_cents: number;
  max_amount_cents: number;
  frequency: string;
  due_day: number;
  category_id: string | null;
  category_name: string | null;
  account_id: string | null;
  account_name: string | null;
  occurrences: number;
  distinct_months: number;
  last_paid_date: string;
  next_expected_date: string;
  is_variable: boolean;
  autopay_suggested: boolean;
  confidence: number;
  reason: string;
  sample_transactions: BillSampleTx[];
}

export interface DiscoverBillsResponse {
  candidates: DiscoveredBillCandidate[];
  dismissed_count: number;
}

export interface OverviewQueryParams {
  timeframe?: OverviewTimeframe;
  month?: string;
  start?: string;
  end?: string;
}

export interface CategorySpendItem {
  category_id: string | null;
  category_name: string;
  color: string;
  spent_cents: number;
  budget_cents: number | null;
  monthly_budget_cents: number | null;
  /** Rollover carried into a single-month view (already included in budget_cents). */
  rollover_cents?: number;
  avg_monthly_spent_cents: number;
  percent_of_spending: number;
  transaction_count: number;
}

export interface MerchantSpendItem {
  merchant: string;
  spent_cents: number;
  transaction_count: number;
}

export interface MonthlyTrendPoint {
  month: string;
  income_cents: number;
  spending_cents: number;
  net_cents: number;
  savings_rate_pct: number;
  saved_invested_cents: number;
}

export interface NetWorthPoint {
  month: string;
  cash_cents: number;
  investments_cents: number;
  retirement_cents: number;
  other_assets_cents: number;
  total_assets_cents: number;
  liabilities_cents: number;
  net_worth_cents: number;
}

export interface NetWorthSummary {
  net_worth_cents: number;
  total_assets_cents: number;
  total_liabilities_cents: number;
  cash_cents: number;
  investments_cents: number;
  retirement_cents: number;
  other_assets_cents: number;
  monthly_change_cents: number;
  period_change_cents: number | null;
  period_change_pct: number | null;
}

export interface TimeframeSummaryItem {
  key: Exclude<OverviewTimeframe, 'custom'>;
  label: string;
  date_range_label: string;
  start_date: string;
  end_date: string;
  month_count: number;
  active_month_count: number;
  income_cents: number;
  spending_cents: number;
  net_savings_cents: number;
  savings_rate_pct: number;
  avg_monthly_income_cents: number;
  avg_monthly_spending_cents: number;
  avg_monthly_savings_cents: number;
  transaction_count: number;
  net_worth_change_cents: number | null;
  net_worth_change_pct: number | null;
}

export interface MonthlyDashboardOverview {
  month: string;
  timeframe: OverviewTimeframe;
  timeframe_label: string;
  date_range_label: string;
  start_date: string;
  end_date: string;
  month_count: number;
  active_month_count: number;
  day_count: number;
  transaction_count: number;
  income_cents: number;
  spending_cents: number;
  net_savings_cents: number;
  savings_rate_pct: number;
  avg_monthly_income_cents: number;
  avg_monthly_spending_cents: number;
  avg_monthly_savings_cents: number;
  prev_month_spending_cents: number;
  spending_delta_pct: number | null;
  prev_income_cents: number;
  income_delta_pct: number | null;
  comparison_label: string | null;
  bills_month: string;
  pending_inbox_count: number;
  net_worth: NetWorthSummary;
  spending_by_category: CategorySpendItem[];
  top_merchants: MerchantSpendItem[];
  monthly_trends: MonthlyTrendPoint[];
  net_worth_trend: NetWorthPoint[];
  timeframe_summaries: TimeframeSummaryItem[];
  bills: BillStatusItem[];
  saved_invested: SavedInvestedSummary;
}

/** A withdrawal out of a retirement account or HSA: may be taxable, comes with a tax form. */
export interface RetirementWithdrawal {
  transfer_id: string;
  transfer_date: string;
  from_account_id: string;
  from_account_name: string;
  from_account_type: string;
  to_account_name: string;
  amount_cents: number;
  tax_form: '1099-R' | '1099-SA';
  note: string;
}

/**
 * Money set aside rather than spent: contributions to investment accounts, rows in a
 * savings-kind category, and mortgage principal, less withdrawals back into cash.
 */
export interface SavedInvestedSummary {
  total_cents: number;
  contributions_cents: number;
  savings_category_cents: number;
  mortgage_principal_cents: number;
  withdrawals_cents: number;
  /** Employee 401(k) deductions from paystubs. */
  payroll_retirement_cents: number;
  /** Employer contributions from retirement statements, spread over each statement period. */
  employer_match_cents: number;
  /** Share of income plus payroll retirement money (see `rate_base_cents`). */
  rate_pct: number;
  /** Income + 401(k) deferrals + employer match. */
  rate_base_cents: number;
  avg_monthly_cents: number;
  monthly_target_cents: number | null;
  /** The monthly target scaled to the selected period. */
  target_cents: number | null;
  retirement_withdrawals: RetirementWithdrawal[];
}

// ── Strongly-typed API request payloads ──────────────────────────────────────

export interface CreateAccountPayload {
  name: string;
  institution: string;
  account_type: string;
  account_class?: 'asset' | 'liability';
  last_four?: string;
  current_balance_cents: number;
  include_in_net_worth?: boolean;
  include_in_cash_flow?: boolean;
  notes?: string;
}

export interface UpdateAccountPayload {
  name?: string;
  institution?: string;
  account_type?: string;
  account_class?: 'asset' | 'liability';
  last_four?: string;
  current_balance_cents?: number;
  include_in_net_worth?: boolean;
  include_in_cash_flow?: boolean;
  is_archived?: boolean;
  notes?: string;
}

export interface CreateCategoryPayload {
  name: string;
  kind: string;
  color: string;
  icon?: string;
  monthly_budget_cents?: number | null;
}

export interface UpdateCategoryPayload {
  name?: string;
  kind?: string;
  color?: string;
  icon?: string;
  monthly_budget_cents?: number | null;
  rollover_enabled?: boolean;
  rollover_start_month?: string | null;
  rollover_carry_negative?: boolean;
  rollover_cap_cents?: number | null;
}

export interface TransactionsQueryParams {
  search?: string;
  search_regex?: boolean;
  merchant?: string;
  account_id?: string;
  category_id?: string;
  document_id?: string;
  has_document?: boolean;
  month?: string;
  from_date?: string;
  to_date?: string;
  direction?: 'all' | 'expense' | 'income';
  include_transfers?: boolean;
  include_excluded?: boolean;
  min_amount_cents?: number;
  max_amount_cents?: number;
  sort_by?: TransactionSortBy;
  limit?: number;
  offset?: number;
}

export interface CreateTransactionPayload {
  account_id: string;
  tx_date: string;
  merchant: string;
  raw_description?: string;
  amount_cents: number;
  category_id?: string | null;
  is_transfer?: boolean;
  notes?: string;
}

export interface UpdateTransactionPayload {
  tx_date?: string;
  merchant?: string;
  amount_cents?: number;
  category_id?: string | null;
  is_transfer?: boolean;
  is_excluded?: boolean;
  notes?: string;
  auto_classify?: boolean;
  apply_to_similar?: boolean;
  create_rule?: boolean;
}

export interface CreateRulePayload {
  name: string;
  priority?: number;
  match_field?: string;
  match_type: string;
  match_pattern: string;
  account_id?: string | null;
  min_amount_cents?: number | null;
  max_amount_cents?: number | null;
  set_category_id?: string | null;
  set_merchant?: string | null;
  set_is_transfer?: boolean | null;
}

export interface UpdateRulePayload {
  name?: string;
  priority?: number;
  match_field?: string;
  match_type?: string;
  match_pattern?: string;
  account_id?: string | null;
  set_category_id?: string | null;
  set_merchant?: string | null;
  set_is_transfer?: boolean | null;
  is_active?: boolean;
}

export interface CreatePaystubPayload {
  pay_date: string;
  period_start?: string | null;
  period_end?: string | null;
  employer: string;
  gross_pay_cents: number;
  net_pay_cents: number;
  federal_tax_cents?: number;
  state_tax_cents?: number;
  fica_tax_cents?: number;
  medicare_tax_cents?: number;
  retirement_401k_cents?: number;
  hsa_cents?: number;
  health_insurance_cents?: number;
  other_pretax_cents?: number;
  post_tax_deductions_cents?: number;
  employer_match_cents?: number;
  deposit_account_id?: string | null;
  retirement_account_id?: string | null;
  hsa_account_id?: string | null;
  notes?: string;
}

export interface CreateBillPayload {
  name: string;
  vendor_pattern?: string;
  vendor_match_type?: BillVendorMatchType;
  category_id?: string | null;
  account_id?: string | null;
  expected_amount_cents: number;
  offset_cents?: number;
  offset_pattern?: string;
  offset_label?: string;
  frequency?: string;
  due_day?: number;
  autopay?: boolean;
  notes?: string;
  anchor_date?: string | null;
}

export interface UpdateBillPayload {
  name?: string;
  vendor_pattern?: string;
  vendor_match_type?: BillVendorMatchType;
  category_id?: string | null;
  account_id?: string | null;
  expected_amount_cents?: number;
  offset_cents?: number;
  offset_pattern?: string;
  offset_label?: string;
  frequency?: string;
  due_day?: number;
  autopay?: boolean;
  is_active?: boolean;
  notes?: string;
  anchor_date?: string | null;
}

export interface BillPatternMatchTx {
  id: string;
  tx_date: string;
  merchant: string;
  raw_description: string;
  amount_cents: number;
  account_id: string;
  account_name: string;
}

export interface PreviewBillPatternPayload {
  vendor_pattern: string;
  vendor_match_type: BillVendorMatchType;
  account_id?: string | null;
  limit?: number;
}

export interface PreviewBillPatternResponse {
  valid: boolean;
  error: string | null;
  matched_count: number;
  distinct_merchants: string[];
  matches: BillPatternMatchTx[];
  skipped_transfer_count: number;
  skipped_transfers: BillPatternMatchTx[];
}

export interface GenerateBillPatternPayload {
  transaction_ids: string[];
  account_id?: string | null;
}

export interface GenerateBillPatternResponse {
  pattern: string;
  vendor_match_type: BillVendorMatchType;
  branches: string[];
  selected_count: number;
  preview: PreviewBillPatternResponse;
}

export interface CreateMortgagePayload {
  account_id?: string | null;
  statement_date: string;
  due_date?: string | null;
  servicer: string;
  loan_number_last_four?: string | null;
  unpaid_principal_cents: number;
  escrow_balance_cents?: number;
  interest_rate_millipct?: number;
  payment_due_cents?: number;
  principal_due_cents?: number;
  interest_due_cents?: number;
  escrow_due_cents?: number;
  ytd_principal_cents?: number;
  ytd_interest_cents?: number;
  ytd_escrow_cents?: number;
  notes?: string;
}

export interface CreateW2Payload {
  tax_year: number;
  employer: string;
  employee_name?: string;
  box1_wages_cents?: number;
  box2_fed_tax_cents?: number;
  box3_ss_wages_cents?: number;
  box4_ss_tax_cents?: number;
  box5_medicare_wages_cents?: number;
  box6_medicare_tax_cents?: number;
  box12_401k_trad_cents?: number;
  box12_401k_roth_cents?: number;
  box12_hsa_cents?: number;
  box12_health_cents?: number;
  box16_state_wages_cents?: number;
  box17_state_tax_cents?: number;
  state_code?: string;
  notes?: string;
}

export interface UpsertTaxReturnPayload {
  tax_year: number;
  filing_status?: string;
  total_income_cents?: number;
  agi_cents?: number;
  deduction_type?: string;
  deduction_cents?: number;
  taxable_income_cents?: number;
  total_tax_cents?: number;
  total_payments_cents?: number;
  refund_cents?: number;
  amount_owed_cents?: number;
  state_tax_cents?: number;
  notes?: string;
}

// ── Investments & Retirement ─────────────────────────────────────────────────

export type InvestmentAssetClass =
  | 'us_equity'
  | 'intl_equity'
  | 'fixed_income'
  | 'real_estate'
  | 'commodities'
  | 'cash'
  | 'other';

export type InvestmentTaxBucket = 'tax_free_roth' | 'tax_deferred' | 'taxable' | 'hsa';

export interface InvestmentStatement {
  id: string;
  account_id: string;
  statement_date: string;
  period_start: string | null;
  beginning_balance_cents: number;
  ending_balance_cents: number;
  cash_balance_cents: number;
  securities_value_cents: number;
  employee_contributions_cents: number;
  employer_contributions_cents: number;
  ytd_employee_contributions_cents: number;
  ytd_employer_contributions_cents: number;
  dividends_cents: number;
  ytd_dividends_cents: number;
  fees_cents: number;
  net_transfers_cents: number;
  gain_loss_cents: number;
  ytd_gain_loss_cents: number;
  vested_balance_cents: number | null;
  prior_year_end_value_cents: number | null;
  estimated_annual_income_cents: number;
  document_id: string | null;
  notes: string;
  created_at: string;
}

export interface InvestmentStatementView extends InvestmentStatement {
  account_name: string;
  account_type: string;
  tax_bucket: InvestmentTaxBucket | string;
  document_filename: string | null;
  holdings_count: number;
  period_return_pct: number | null;
}

export interface InvestmentHolding {
  id: string;
  account_id: string;
  statement_id: string | null;
  as_of_date: string;
  symbol: string;
  name: string;
  asset_class: InvestmentAssetClass | string;
  quantity: number;
  price_cents: number;
  market_value_cents: number;
  cost_basis_cents: number | null;
  unrealized_gain_cents: number | null;
  prior_market_value_cents: number | null;
  est_annual_income_cents: number | null;
  yield_bps: number | null;
  weight_bps: number | null;
  notes: string;
  created_at: string;
}

export interface InvestmentHoldingView extends InvestmentHolding {
  account_name: string;
  account_type: string;
  tax_bucket: InvestmentTaxBucket | string;
  asset_class_label: string;
  portfolio_weight_pct: number;
  unrealized_gain_pct: number | null;
}

export interface HoldingAccountSlice {
  account_id: string;
  account_name: string;
  tax_bucket: InvestmentTaxBucket | string;
  quantity: number;
  market_value_cents: number;
}

export interface AggregatedHolding {
  symbol: string;
  name: string;
  asset_class: InvestmentAssetClass | string;
  asset_class_label: string;
  total_quantity: number;
  weighted_price_cents: number;
  total_market_value_cents: number;
  total_cost_basis_cents: number | null;
  total_unrealized_gain_cents: number | null;
  unrealized_gain_pct: number | null;
  total_est_annual_income_cents: number;
  effective_yield_pct: number | null;
  portfolio_weight_pct: number;
  accounts: HoldingAccountSlice[];
}

export interface AllocationBucket {
  key: string;
  label: string;
  color: string;
  value_cents: number;
  pct: number;
  count: number;
}

export interface InvestmentPerformancePoint {
  month: string;
  total_value_cents: number;
  brokerage_cents: number;
  retirement_cents: number;
  hsa_cents: number;
  period_contributions_cents: number;
  period_employer_match_cents: number;
  period_dividends_cents: number;
  period_fees_cents: number;
  period_gain_loss_cents: number;
  by_account: Record<string, number>;
}

export interface PortfolioSummaryKpis {
  total_value_cents: number;
  brokerage_value_cents: number;
  retirement_value_cents: number;
  hsa_value_cents: number;
  total_cash_cents: number;
  total_securities_cents: number;
  total_vested_cents: number;
  unvested_cents: number;
  total_cost_basis_cents: number;
  total_unrealized_gain_cents: number;
  total_unrealized_gain_pct: number | null;
  cost_basis_coverage_value_cents: number;
  ytd_year: number;
  ytd_employee_contributions_cents: number;
  ytd_employer_contributions_cents: number;
  ytd_dividends_cents: number;
  ytd_gain_loss_cents: number;
  est_annual_dividend_income_cents: number;
  portfolio_yield_pct: number | null;
  latest_period_change_cents: number;
  latest_period_return_pct: number | null;
}

export interface InvestmentAccountSummary {
  account: Account;
  tax_bucket: InvestmentTaxBucket | string;
  tax_bucket_label: string;
  latest_statement: InvestmentStatement | null;
  latest_document_id: string | null;
  statement_count: number;
  holdings_count: number;
  cash_balance_cents: number;
  securities_value_cents: number;
  cost_basis_cents: number | null;
  unrealized_gain_cents: number | null;
  unrealized_gain_pct: number | null;
  ytd_employee_contributions_cents: number;
  ytd_employer_contributions_cents: number;
  ytd_dividends_cents: number;
  ytd_gain_loss_cents: number;
  ytd_return_pct: number | null;
  latest_period_return_pct: number | null;
  est_annual_income_cents: number;
  vested_balance_cents: number | null;
  share_of_portfolio_pct: number;
}

export interface DetectedContributionDefaults {
  annual_gross_salary_cents: number;
  monthly_401k_employee_cents: number;
  monthly_401k_employer_match_cents: number;
  implied_employee_401k_bps: number;
  implied_employer_match_rate_bps: number;
  monthly_ira_cents: number;
  monthly_hsa_cents: number;
  monthly_brokerage_cents: number;
  paystub_count_used: number;
  source_note: string;
}

export interface ProjectionSettingsPayload {
  current_age: number;
  retirement_age: number;
  annual_salary_cents: number;
  salary_growth_bps: number;
  expected_return_bps: number;
  inflation_bps: number;
  safe_withdrawal_bps: number;
  employee_401k_mode: 'percent' | 'fixed_monthly';
  employee_401k_bps: number;
  employee_401k_monthly_cents: number;
  employer_match_mode: 'formula' | 'fixed_monthly';
  employer_match_rate_bps: number;
  employer_match_cap_bps: number;
  employer_base_bps: number;
  employer_match_monthly_cents: number;
  ira_monthly_cents: number;
  brokerage_monthly_cents: number;
  hsa_monthly_cents: number;
  extra_monthly_cents: number;
  annual_lump_sum_cents: number;
  enforce_irs_401k_cap: boolean;
  included_account_ids: string[];
}

export interface InvestmentsOverviewResponse {
  summary: PortfolioSummaryKpis;
  accounts: InvestmentAccountSummary[];
  performance_history: InvestmentPerformancePoint[];
  holdings: InvestmentHoldingView[];
  aggregated_holdings: AggregatedHolding[];
  asset_allocation: AllocationBucket[];
  tax_bucket_allocation: AllocationBucket[];
  statements: InvestmentStatementView[];
  detected_defaults: DetectedContributionDefaults;
  projection_settings: ProjectionSettingsPayload;
  unparsed_statement_docs: number;
}

export interface SyncInvestmentDocsResult {
  documents_scanned: number;
  statements_synced: number;
  holdings_synced: number;
}

export interface UpsertInvestmentStatementPayload {
  account_id: string;
  statement_date: string;
  period_start?: string | null;
  beginning_balance_cents?: number;
  ending_balance_cents: number;
  cash_balance_cents?: number;
  securities_value_cents?: number;
  employee_contributions_cents?: number;
  employer_contributions_cents?: number;
  ytd_employee_contributions_cents?: number;
  ytd_employer_contributions_cents?: number;
  dividends_cents?: number;
  ytd_dividends_cents?: number;
  fees_cents?: number;
  net_transfers_cents?: number;
  gain_loss_cents?: number;
  ytd_gain_loss_cents?: number;
  vested_balance_cents?: number | null;
  prior_year_end_value_cents?: number | null;
  estimated_annual_income_cents?: number;
  notes?: string;
  update_balance_snapshot?: boolean;
}

export interface CreateInvestmentHoldingPayload {
  account_id: string;
  as_of_date: string;
  symbol: string;
  name?: string;
  asset_class?: InvestmentAssetClass;
  quantity?: number;
  price_cents?: number;
  market_value_cents: number;
  cost_basis_cents?: number | null;
  unrealized_gain_cents?: number | null;
  est_annual_income_cents?: number | null;
  yield_bps?: number | null;
  notes?: string;
}

export interface UpdateInvestmentHoldingPayload {
  symbol?: string;
  name?: string;
  asset_class?: InvestmentAssetClass;
  quantity?: number;
  price_cents?: number;
  market_value_cents?: number;
  cost_basis_cents?: number | null;
  est_annual_income_cents?: number | null;
  notes?: string;
}

export interface SnapshotPoint {
  date: string;
  balance_cents: number;
  source: string;
}

/** One snapshot-to-snapshot period, in balance terms (a debt's balance is what is owed). */
export interface ReconciledPeriod {
  start_date: string;
  end_date: string;
  start_balance_cents: number;
  end_balance_cents: number;
  change_cents: number;
  transfers_in_cents: number;
  transfers_out_cents: number;
  /** Non-transfer transactions: spending, income, interest. */
  other_activity_cents: number;
  /** Change not explained by transfers or activity; market growth for investments. */
  unexplained_cents: number;
  warning: string | null;
}

export interface BalanceWarning {
  account_id: string;
  account_name: string;
  start_date: string;
  end_date: string;
  unexplained_cents: number;
  message: string;
}

export interface AccountDetail {
  account: Account;
  is_investment: boolean;
  transaction_count: number;
  snapshots: SnapshotPoint[];
  /** Newest first. */
  periods: ReconciledPeriod[];
  transfers: Transfer[];
  total_transfers_in_cents: number;
  total_transfers_out_cents: number;
  total_other_activity_cents: number;
  total_unexplained_cents: number;
  warnings: BalanceWarning[];
}

export type ReturnsRange = 'ytd' | '12m' | 'all';

export interface AccountReturn {
  account_id: string;
  account_name: string;
  account_type: string;
  /** ledger: transfers from the ledger; statements: contributions reported on statements; none: neither. */
  flow_source: 'ledger' | 'statements' | 'none' | '';
  start_date: string;
  start_value_cents: number;
  end_date: string;
  end_value_cents: number;
  contributions_cents: number;
  withdrawals_cents: number;
  growth_cents: number;
  return_pct: number | null;
}

export interface ReturnsReport {
  range: ReturnsRange;
  from_date: string | null;
  accounts: AccountReturn[];
  total: AccountReturn | null;
}
