import type {
  ActivityImportReport,
  Account,
  AccountDetail,
  BalanceWarning,
  ReturnsRange,
  ReturnsReport,
  AiChatHistoryItem,
  AiStatus,
  AiStreamEvent,
  ApiTokenRow,
  AuthStatus,
  BalanceSnapshot,
  BillStatusItem,
  BudgetMonthResponse,
  BudgetNormalizeMethod,
  BudgetSuggestionsResponse,
  CategorizationRule,
  Category,
  CategorySuggestion,
  ClassificationResult,
  CommitDocumentPayload,
  CommitResult,
  CreateAccountPayload,
  CreateBillPayload,
  CreateCategoryPayload,
  CreateInvestmentHoldingPayload,
  CreateMortgagePayload,
  CreateParserProfilePayload,
  CreatePaystubPayload,
  CreateRulePayload,
  CreateTokenResponse,
  CreateTransactionPayload,
  CreateW2Payload,
  DeleteDocumentResponse,
  DiscoverBillsResponse,
  DocumentRecord,
  DocumentVaultQueryParams,
  DocumentVaultResponse,
  GenerateBillPatternPayload,
  GenerateBillPatternResponse,
  InvestmentHolding,
  InvestmentsOverviewResponse,
  InvestmentStatement,
  MonthlyAiInsights,
  MonthlyDashboardOverview,
  MortgageOverview,
  MortgageStatement,
  NetWorthPoint,
  NormalizeBudgetsPayload,
  NormalizeBudgetsResponse,
  OverviewQueryParams,
  ParserProfile,
  Paystub,
  PaystubYtdSummary,
  PreviewBillPatternPayload,
  PreviewBillPatternResponse,
  ProjectionSettingsPayload,
  RecurringBill,
  ReparseDocumentPayload,
  SyncInvestmentDocsResult,
  SystemInfo,
  TaxesOverviewResponse,
  TaxReturn,
  TransactionExpanded,
  TransactionsPage,
  Transfer,
  TransferKind,
  TransferCandidate,
  TransferMatchSummary,
  TransactionsQueryParams,
  TransactionsSummaryResponse,
  UiContextSnapshot,
  UpdateAccountPayload,
  UpdateAiConfigPayload,
  UpdateBillPayload,
  UpdateCategoryPayload,
  UpdateInvestmentHoldingPayload,
  UpdateRulePayload,
  UpdateTransactionPayload,
  UpdateTransactionResponse,
  UploadItemOutcome,
  UpsertInvestmentStatementPayload,
  UpsertTaxReturnPayload,
  User,
  W2Form,
} from './types';

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

function buildOverviewQuery(params: string | OverviewQueryParams): string {
  const sp = new URLSearchParams();
  if (typeof params === 'string') {
    sp.set('month', params);
  } else {
    if (params.timeframe) sp.set('timeframe', params.timeframe);
    if (params.month) sp.set('month', params.month);
    if (params.start) sp.set('start', params.start);
    if (params.end) sp.set('end', params.end);
  }
  return sp.toString();
}

function buildQueryString(params: object): string {
  const sp = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && v !== '') {
      sp.set(k, String(v));
    }
  }
  return sp.toString();
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const headers: Record<string, string> = {};
  if (!(init?.body instanceof FormData)) {
    headers['Content-Type'] = 'application/json';
  }
  const resp = await fetch(`/api/v1${path}`, {
    credentials: 'include',
    ...init,
    headers: {
      ...headers,
      ...(init?.headers as Record<string, string> | undefined),
    },
  });

  if (!resp.ok) {
    let msg = `Request failed (${resp.status})`;
    try {
      const errBody = await resp.json();
      if (errBody?.error) msg = errBody.error;
    } catch {
      // ignore non-JSON body
    }
    throw new ApiError(resp.status, msg);
  }

  return resp.json() as Promise<T>;
}

export const api = {
  // Auth
  authStatus: () => request<AuthStatus>('/auth/status'),
  setup: (body: { username: string; password: string; display_name?: string }) =>
    request<User>('/auth/setup', { method: 'POST', body: JSON.stringify(body) }),
  login: (body: { username: string; password: string }) =>
    request<User>('/auth/login', { method: 'POST', body: JSON.stringify(body) }),
  logout: () => request<{ ok: boolean }>('/auth/logout', { method: 'POST' }),
  changePassword: (body: { current_password: string; new_password: string }) =>
    request<{ ok: boolean }>('/auth/password', { method: 'POST', body: JSON.stringify(body) }),
  listTokens: () => request<ApiTokenRow[]>('/auth/tokens'),
  createToken: (name: string) =>
    request<CreateTokenResponse>('/auth/tokens', {
      method: 'POST',
      body: JSON.stringify({ name }),
    }),
  revokeToken: (id: string) => request<{ ok: boolean }>(`/auth/tokens/${id}`, { method: 'DELETE' }),

  // Dashboard
  dashboardOverview: (params: string | OverviewQueryParams) =>
    request<MonthlyDashboardOverview>(`/dashboard/overview?${buildOverviewQuery(params)}`),
  netWorthHistory: (months = 12) => request<NetWorthPoint[]>(`/dashboard/net-worth?months=${months}`),
  setSavingsTarget: (monthlyTargetCents: number | null) =>
    request<{ monthly_target_cents: number | null }>('/dashboard/savings-target', {
      method: 'PUT',
      body: JSON.stringify({ monthly_target_cents: monthlyTargetCents }),
    }),

  // Accounts & Snapshots
  listAccounts: () => request<Account[]>('/accounts'),
  createAccount: (body: CreateAccountPayload) =>
    request<Account>('/accounts', { method: 'POST', body: JSON.stringify(body) }),
  updateAccount: (id: string, body: UpdateAccountPayload) =>
    request<Account>(`/accounts/${id}`, { method: 'PATCH', body: JSON.stringify(body) }),
  deleteAccount: (id: string) => request<{ ok: boolean }>(`/accounts/${id}`, { method: 'DELETE' }),
  listSnapshots: (accountId: string) => request<BalanceSnapshot[]>(`/accounts/${accountId}/snapshots`),
  getAccountDetail: (accountId: string) =>
    request<AccountDetail>(`/accounts/${encodeURIComponent(accountId)}/detail`),
  listBalanceWarnings: () => request<BalanceWarning[]>('/accounts/balance-warnings'),
  upsertSnapshot: (accountId: string, body: { snapshot_date: string; balance_cents: number; notes?: string }) =>
    request<BalanceSnapshot>(`/accounts/${accountId}/snapshots`, {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  bulkCheckIn: (body: {
    snapshot_date?: string;
    notes?: string;
    entries: { account_id: string; balance_cents: number }[];
  }) =>
    request<{ ok: boolean; updated: number }>('/accounts/check-in', {
      method: 'POST',
      body: JSON.stringify(body),
    }),

  // Categories
  listCategories: () => request<Category[]>('/categories'),
  getBudgetMonth: (month?: string) =>
    request<BudgetMonthResponse>(
      `/budgets/month${month ? `?month=${encodeURIComponent(month)}` : ''}`
    ),
  getBudgetSuggestions: (params?: {
    months?: number;
    method?: BudgetNormalizeMethod;
    round_to_cents?: number;
    buffer_pct?: number;
  }) => {
    const qs = params ? buildQueryString(params) : '';
    return request<BudgetSuggestionsResponse>(
      qs ? `/categories/budget-suggestions?${qs}` : '/categories/budget-suggestions'
    );
  },
  normalizeBudgets: (body: NormalizeBudgetsPayload) =>
    request<NormalizeBudgetsResponse>('/categories/normalize-budgets', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  createCategory: (body: CreateCategoryPayload) =>
    request<Category>('/categories', { method: 'POST', body: JSON.stringify(body) }),
  updateCategory: (id: string, body: UpdateCategoryPayload) =>
    request<Category>(`/categories/${id}`, { method: 'PATCH', body: JSON.stringify(body) }),
  deleteCategory: (id: string) => request<{ ok: boolean }>(`/categories/${id}`, { method: 'DELETE' }),

  // Transactions
  listTransactions: (params: TransactionsQueryParams) =>
    request<TransactionsPage>(`/transactions?${buildQueryString(params)}`),
  transactionsSummary: (params: TransactionsQueryParams) =>
    request<TransactionsSummaryResponse>(`/transactions/summary?${buildQueryString(params)}`),
  createTransaction: (body: CreateTransactionPayload) =>
    request<TransactionExpanded>('/transactions', { method: 'POST', body: JSON.stringify(body) }),
  updateTransaction: (id: string, body: UpdateTransactionPayload) =>
    request<UpdateTransactionResponse>(`/transactions/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(body),
    }),
  bulkUpdateTransactions: (body: {
    ids: string[];
    category_id?: string | null;
    is_transfer?: boolean;
    delete?: boolean;
  }) =>
    request<{ updated: number }>('/transactions/bulk', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  deleteTransaction: (id: string) =>
    request<{ ok: boolean }>(`/transactions/${id}`, { method: 'DELETE' }),

  // Transfers between accounts
  listTransfers: (accountId?: string) =>
    request<Transfer[]>(
      `/transfers${accountId ? `?account_id=${encodeURIComponent(accountId)}` : ''}`,
    ),
  autoMatchTransfers: () =>
    request<TransferMatchSummary>('/transfers/auto-match', { method: 'POST' }),
  transferCandidates: (txId: string) =>
    request<TransferCandidate[]>(`/transfers/candidates/${encodeURIComponent(txId)}`),
  linkTransfer: (body: {
    tx_id: string;
    other_tx_id?: string;
    counterparty_account_id?: string;
  }) => request<Transfer>('/transfers', { method: 'POST', body: JSON.stringify(body) }),
  setTransferKind: (id: string, kind: TransferKind) =>
    request<Transfer>(`/transfers/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify({ kind }),
    }),
  unlinkTransfer: (id: string) =>
    request<{ ok: boolean }>(`/transfers/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // Inbox & Documents
  listDocuments: (status?: string) =>
    request<DocumentRecord[]>(status ? `/inbox?status=${encodeURIComponent(status)}` : '/inbox'),
  getDocument: (id: string) => request<DocumentRecord>(`/inbox/${id}`),
  updateDocument: (id: string, body: { account_id?: string | null }) =>
    request<DocumentRecord>(`/inbox/${id}`, { method: 'PATCH', body: JSON.stringify(body) }),
  listDocumentVault: (params: DocumentVaultQueryParams = {}) => {
    const qs = buildQueryString(params);
    return request<DocumentVaultResponse>(qs ? `/inbox/vault?${qs}` : '/inbox/vault');
  },
  uploadDocuments: (files: File[], accountId?: string) => {
    const fd = new FormData();
    if (accountId) fd.append('account_id', accountId);
    for (const f of files) fd.append('file', f);
    return request<UploadItemOutcome[]>('/inbox/upload', { method: 'POST', body: fd });
  },
  scanInboxFolder: () =>
    request<{ ingested: number; inbox_dir: string }>('/inbox/scan-folder', { method: 'POST' }),
  reparseAllStaged: () =>
    request<{ reparsed: number }>('/inbox/reparse-all', { method: 'POST' }),
  previewStatementActivity: () => request<ActivityImportReport>('/inbox/statement-activity'),
  importStatementActivity: () =>
    request<ActivityImportReport>('/inbox/statement-activity', { method: 'POST' }),
  reparseDocument: (id: string, body: ReparseDocumentPayload) =>
    request<DocumentRecord>(`/inbox/${id}/reparse`, {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  commitDocument: (id: string, body: CommitDocumentPayload) =>
    request<CommitResult>(`/inbox/${id}/commit`, {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  discardDocument: (id: string) =>
    request<{ ok: boolean }>(`/inbox/${id}/discard`, { method: 'POST' }),
  reimportDocument: (id: string) =>
    request<{ document: DocumentRecord; deleted_records: { total: number } }>(
      `/inbox/${id}/reimport`,
      { method: 'POST' }
    ),
  deleteDocument: (id: string, opts?: { deleteRecords?: boolean }) =>
    request<DeleteDocumentResponse>(
      opts?.deleteRecords ? `/inbox/${id}?delete_records=true` : `/inbox/${id}`,
      { method: 'DELETE' }
    ),

  // Parser profiles
  listParserProfiles: () => request<ParserProfile[]>('/parsers'),
  createParserProfile: (body: CreateParserProfilePayload) =>
    request<ParserProfile>('/parsers', { method: 'POST', body: JSON.stringify(body) }),
  deleteParserProfile: (id: string) =>
    request<{ ok: boolean }>(`/parsers/${id}`, { method: 'DELETE' }),

  // Rules
  listRules: () => request<CategorizationRule[]>('/rules'),
  createRule: (body: CreateRulePayload) =>
    request<CategorizationRule>('/rules', { method: 'POST', body: JSON.stringify(body) }),
  updateRule: (id: string, body: UpdateRulePayload) =>
    request<CategorizationRule>(`/rules/${id}`, { method: 'PATCH', body: JSON.stringify(body) }),
  deleteRule: (id: string) => request<{ ok: boolean }>(`/rules/${id}`, { method: 'DELETE' }),
  applyRules: (onlyUncategorized = false) =>
    request<{ updated: number }>('/rules/apply', {
      method: 'POST',
      body: JSON.stringify({ only_uncategorized: onlyUncategorized }),
    }),
  classifyPurchase: (body: { description: string; merchant?: string; amount_cents?: number }) =>
    request<ClassificationResult>('/rules/classify', {
      method: 'POST',
      body: JSON.stringify(body),
    }),

  // Paystubs
  listPaystubs: (year?: number) =>
    request<Paystub[]>(year ? `/paystubs?year=${year}` : '/paystubs'),
  paystubsSummary: (year?: number) =>
    request<PaystubYtdSummary>(year ? `/paystubs/summary?year=${year}` : '/paystubs/summary'),
  createPaystub: (body: CreatePaystubPayload) =>
    request<Paystub>('/paystubs', { method: 'POST', body: JSON.stringify(body) }),
  deletePaystub: (id: string) => request<{ ok: boolean }>(`/paystubs/${id}`, { method: 'DELETE' }),

  // Bills
  listBills: (month: string) =>
    request<BillStatusItem[]>(`/bills?month=${encodeURIComponent(month)}`),
  createBill: (body: CreateBillPayload) =>
    request<RecurringBill>('/bills', { method: 'POST', body: JSON.stringify(body) }),
  bulkCreateBills: (bills: CreateBillPayload[]) =>
    request<RecurringBill[]>('/bills/bulk', { method: 'POST', body: JSON.stringify({ bills }) }),
  previewBillPattern: (body: PreviewBillPatternPayload) =>
    request<PreviewBillPatternResponse>('/bills/pattern/preview', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  generateBillPattern: (body: GenerateBillPatternPayload) =>
    request<GenerateBillPatternResponse>('/bills/pattern/generate', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  discoverBills: () => request<DiscoverBillsResponse>('/bills/discover'),
  dismissBillCandidate: (fingerprint: string) =>
    request<{ ok: boolean; dismissed_count: number }>('/bills/discover/dismiss', {
      method: 'POST',
      body: JSON.stringify({ fingerprint }),
    }),
  resetDismissedBillCandidates: () =>
    request<{ ok: boolean }>('/bills/discover/reset-dismissed', { method: 'POST' }),
  updateBill: (id: string, body: UpdateBillPayload) =>
    request<RecurringBill>(`/bills/${id}`, { method: 'PATCH', body: JSON.stringify(body) }),
  deleteBill: (id: string) => request<{ ok: boolean }>(`/bills/${id}`, { method: 'DELETE' }),
  markBillPaid: (
    id: string,
    body: { billing_month: string; amount_cents?: number; due_date?: string; paid_date?: string }
  ) =>
    request<{ ok: boolean }>(`/bills/${id}/pay`, { method: 'POST', body: JSON.stringify(body) }),
  unmarkBillPaid: (id: string, month: string) =>
    request<{ ok: boolean; removed: number }>(
      `/bills/${id}/pay?month=${encodeURIComponent(month)}`,
      { method: 'DELETE' }
    ),

  // Mortgages
  listMortgages: () => request<MortgageOverview>('/mortgages'),
  createMortgage: (body: CreateMortgagePayload) =>
    request<MortgageStatement>('/mortgages', { method: 'POST', body: JSON.stringify(body) }),
  deleteMortgage: (id: string) =>
    request<{ ok: boolean }>(`/mortgages/${id}`, { method: 'DELETE' }),

  // Investments & Retirement
  investmentsOverview: () => request<InvestmentsOverviewResponse>('/investments/overview'),
  investmentReturns: (range: ReturnsRange) =>
    request<ReturnsReport>(`/investments/returns?range=${range}`),
  syncInvestmentDocuments: () =>
    request<SyncInvestmentDocsResult>('/investments/sync-documents', { method: 'POST' }),
  upsertInvestmentStatement: (body: UpsertInvestmentStatementPayload) =>
    request<InvestmentStatement>('/investments/statements', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  deleteInvestmentStatement: (id: string) =>
    request<{ ok: boolean }>(`/investments/statements/${id}`, { method: 'DELETE' }),
  createInvestmentHolding: (body: CreateInvestmentHoldingPayload) =>
    request<InvestmentHolding>('/investments/holdings', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  updateInvestmentHolding: (id: string, body: UpdateInvestmentHoldingPayload) =>
    request<InvestmentHolding>(`/investments/holdings/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(body),
    }),
  deleteInvestmentHolding: (id: string) =>
    request<{ ok: boolean }>(`/investments/holdings/${id}`, { method: 'DELETE' }),
  saveProjectionSettings: (body: ProjectionSettingsPayload) =>
    request<ProjectionSettingsPayload>('/investments/projection-settings', {
      method: 'PUT',
      body: JSON.stringify(body),
    }),

  // Taxes (W-2 & Form 1040)
  taxesOverview: () => request<TaxesOverviewResponse>('/taxes/overview'),
  createW2: (body: CreateW2Payload) =>
    request<W2Form>('/taxes/w2', { method: 'POST', body: JSON.stringify(body) }),
  deleteW2: (id: string) => request<{ ok: boolean }>(`/taxes/w2/${id}`, { method: 'DELETE' }),
  upsertTaxReturn: (body: UpsertTaxReturnPayload) =>
    request<TaxReturn>('/taxes/returns', { method: 'POST', body: JSON.stringify(body) }),
  deleteTaxReturn: (id: string) =>
    request<{ ok: boolean }>(`/taxes/returns/${id}`, { method: 'DELETE' }),

  // AI Assistant & Provider Config (Gemini or Local OpenAI-Compatible)
  aiStatus: () => request<AiStatus>('/ai/status'),
  refreshAiModels: () => request<AiStatus>('/ai/refresh-models', { method: 'POST' }),
  updateAiConfig: (body: UpdateAiConfigPayload) =>
    request<AiStatus>('/ai/config', { method: 'POST', body: JSON.stringify(body) }),
  aiChatStream: async (
    body: {
      message: string;
      history?: AiChatHistoryItem[];
      ui_context?: UiContextSnapshot;
    },
    onEvent: (event: AiStreamEvent) => void,
    signal?: AbortSignal
  ): Promise<void> => {
    const resp = await fetch('/api/v1/ai/chat/stream', {
      method: 'POST',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream' },
      body: JSON.stringify(body),
      signal,
    });
    if (!resp.ok) {
      let msg = `Request failed (${resp.status})`;
      try {
        const errBody = await resp.json();
        if (errBody?.error) msg = errBody.error;
      } catch {
        // ignore non-JSON body
      }
      throw new ApiError(resp.status, msg);
    }
    if (!resp.body) {
      throw new ApiError(500, 'Empty stream body');
    }
    const reader = resp.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const blocks = buffer.split(/\r?\n\r?\n/);
      buffer = blocks.pop() ?? '';
      for (const block of blocks) {
        const dataLines = block
          .split(/\r?\n/)
          .filter((l) => l.startsWith('data:'))
          .map((l) => l.slice(5).trim());
        if (dataLines.length === 0) continue;
        const payload = dataLines.join('\n');
        try {
          const parsed = JSON.parse(payload) as AiStreamEvent;
          onEvent(parsed);
        } catch {
          // ignore malformed keepalive / partial frame
        }
      }
    }
  },
  monthlyInsights: (params: string | OverviewQueryParams) =>
    request<MonthlyAiInsights>(`/ai/insights?${buildOverviewQuery(params)}`, {
      method: 'POST',
    }),
  suggestCategories: () =>
    request<CategorySuggestion[]>('/ai/suggest-categories', { method: 'POST' }),
  assistParseDocument: (docId: string) =>
    request<DocumentRecord>(`/ai/assist-parse/${docId}`, { method: 'POST' }),

  // Integrations & System
  systemInfo: () => request<SystemInfo>('/integrations/system'),
  providers: () =>
    request<{
      providers: {
        id: string;
        name: string;
        status: string;
        description: string;
        requires_bank_login: boolean;
      }[];
    }>('/integrations/providers'),
  loadDemoData: () => request<{ ok: boolean }>('/integrations/demo/load', { method: 'POST' }),
  clearDemoData: () => request<{ ok: boolean }>('/integrations/demo/clear', { method: 'POST' }),
};
