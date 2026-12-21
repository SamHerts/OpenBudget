export interface StagedTransaction {
  tx_date: string;
  post_date: string | null;
  merchant: string;
  raw_description: string;
  amount_cents: number;
  category_id: string | null;
  category_name: string | null;
  is_transfer: boolean;
  external_tx_id: string | null;
  dedup_hash: string;
  is_duplicate: boolean;
  include: boolean;
  notes?: string;
}

export interface PaystubLineItem {
  label: string;
  group: string;
  amount_cents: number;
}

export interface StagedPaystub {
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
  line_items: PaystubLineItem[];
}

export interface StagedBill {
  vendor: string;
  due_date: string | null;
  billing_month: string | null;
  amount_due_cents: number;
  account_number: string | null;
  matched_bill_id: string | null;
  mark_paid: boolean;
}

export interface StagedMortgage {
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
  matched_bill_id: string | null;
}

export interface StagedW2 {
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
}

export interface StagedTaxReturn {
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
}

export interface StagedHolding {
  symbol: string;
  name: string;
  asset_class: string;
  quantity: number;
  price_cents: number;
  market_value_cents: number;
  cost_basis_cents: number | null;
  unrealized_gain_cents: number | null;
  prior_market_value_cents: number | null;
  est_annual_income_cents: number | null;
  yield_bps: number | null;
  weight_bps: number | null;
}

export interface StagedInvestmentStatement {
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
  holdings: StagedHolding[];
}

export type DocumentKind =
  | 'statement'
  | 'paystub'
  | 'bill'
  | 'balance_statement'
  | 'mortgage'
  | 'w2'
  | 'tax_return'
  | 'unknown';

export interface ParsedDocument {
  document_kind: DocumentKind;
  parser_used: string;
  detected_institution: string | null;
  detected_account_last_four: string | null;
  suggested_account_name?: string | null;
  suggested_account_type?: string | null;
  statement_date: string | null;
  ending_balance_cents: number | null;
  transactions: StagedTransaction[];
  paystub: StagedPaystub | null;
  bill: StagedBill | null;
  mortgage?: StagedMortgage | null;
  w2?: StagedW2 | null;
  tax_return?: StagedTaxReturn | null;
  investment_statement?: StagedInvestmentStatement | null;
  csv_headers: string[] | null;
  csv_sample_rows: string[][] | null;
  warnings: string[];
}

export interface DocumentRecord {
  id: string;
  original_filename: string;
  stored_path: string;
  mime_type: string;
  file_size_bytes: number;
  sha256: string;
  source: string;
  document_kind: string;
  parser_used: string;
  account_id: string | null;
  status: 'staged' | 'committed' | 'error' | 'discarded';
  extracted_text: string | null;
  staged_payload_json: string | null;
  warnings_json: string;
  error_message: string | null;
  statement_date: string | null;
  committed_at: string | null;
  created_at: string;
}

export interface DocumentVaultItem {
  id: string;
  original_filename: string;
  mime_type: string;
  file_size_bytes: number;
  sha256: string;
  source: string;
  document_kind: string;
  parser_used: string;
  account_id: string | null;
  account_name: string | null;
  status: 'staged' | 'committed' | 'error' | 'discarded';
  error_message: string | null;
  statement_date: string | null;
  committed_at: string | null;
  created_at: string;
  has_extracted_text: number;
  transaction_count: number;
  balance_snapshot_count: number;
  paystub_count: number;
  bill_payment_count: number;
  mortgage_statement_count: number;
  investment_statement_count?: number;
  w2_count: number;
  tax_return_count: number;
  /** Parsed payload; only present for documents awaiting review (staged / error). */
  staged_payload_json?: string | null;
}

export interface DocumentVaultKindStat {
  kind: string;
  count: number;
  total_bytes: number;
}

export interface DocumentVaultStatusStat {
  status: string;
  count: number;
}

export interface DocumentVaultSummary {
  total_count: number;
  total_bytes: number;
  by_kind: DocumentVaultKindStat[];
  by_status: DocumentVaultStatusStat[];
  years: string[];
}

export interface DocumentVaultResponse {
  items: DocumentVaultItem[];
  total: number;
  summary: DocumentVaultSummary;
}

export interface DocumentVaultQueryParams {
  /** Exact status, or `needs_review` for staged + error. */
  status?: string;
  kind?: string;
  account_id?: string;
  year?: string;
  search?: string;
  limit?: number;
  offset?: number;
  sort?: 'date' | 'added' | 'file' | 'type' | 'status' | 'size' | 'account';
  dir?: 'asc' | 'desc';
}

export interface UploadItemOutcome {
  filename: string;
  document: DocumentRecord | null;
  error: string | null;
}

export interface DeletedDocumentRecords {
  transactions: number;
  balance_snapshots: number;
  paystubs: number;
  bill_payments: number;
  mortgage_statements: number;
  investment_statements: number;
  w2_forms: number;
  tax_returns: number;
  total: number;
}

export interface DeleteDocumentResponse {
  ok: boolean;
  deleted_records: DeletedDocumentRecords;
}

export interface CommitResult {
  document_id: string;
  transactions_inserted: number;
  transactions_skipped: number;
  balance_snapshot_recorded: boolean;
  /** Transfer pairs linked automatically by this commit. */
  transfers_linked: number;
  paystub_id: string | null;
  bill_payment_id: string | null;
  mortgage_statement_id?: string | null;
  w2_id?: string | null;
  tax_return_id?: string | null;
  investment_statement_id?: string | null;
  holdings_inserted?: number;
}

/** A committed statement whose activity the current parsers can read but the ledger lacks. */
export interface ActivityDocument {
  document_id: string;
  filename: string;
  account_id: string;
  account_name: string;
  statement_date: string | null;
  parser_used: string;
  /** Activity rows the parser read. */
  found: number;
  /** Rows not already in the account (what an import adds). */
  new: number;
  new_amount_cents: number;
  /** Add-up check and other parser warnings. */
  warnings: string[];
  error: string | null;
}

export interface ActivityImportReport {
  dry_run: boolean;
  documents_scanned: number;
  documents: ActivityDocument[];
  transactions_inserted: number;
  transfers_linked: number;
}

export interface ParserProfile {
  id: string;
  name: string;
  format: string;
  institution: string;
  default_account_id: string | null;
  config_json: string;
  is_builtin: number;
  created_at: string;
}

export interface CsvMappingConfig {
  date_column: string;
  post_date_column?: string | null;
  description_column: string;
  merchant_column?: string | null;
  amount_column?: string | null;
  debit_column?: string | null;
  credit_column?: string | null;
  balance_column?: string | null;
  category_column?: string | null;
  invert_sign?: boolean;
  skip_rows?: number;
}

export interface PdfRegexConfig {
  detect_pattern: string;
  date_regex?: string | null;
  balance_regex?: string | null;
  transaction_regex?: string | null;
  invert_sign?: boolean;
}

export interface ReparseDocumentPayload {
  csv_config?: CsvMappingConfig;
  save_profile_name?: string;
  institution?: string;
  forced_document_kind?: string;
  account_id?: string | null;
}

export interface CommitDocumentPayload {
  account_id?: string | null;
  payload: ParsedDocument;
  record_balance_snapshot?: boolean;
  deposit_account_id?: string | null;
  retirement_account_id?: string | null;
  hsa_account_id?: string | null;
  create_paystub_deposit_tx?: boolean;
}

export interface CreateParserProfilePayload {
  name: string;
  format: 'csv' | 'pdf_statement' | 'pdf_bill' | 'pdf_paystub';
  institution: string;
  config_json: CsvMappingConfig | PdfRegexConfig;
}
