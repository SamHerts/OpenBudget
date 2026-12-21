import type { TransactionChartMode, TransactionSortBy } from './ledger';

export type PageKey =
  | 'dashboard'
  | 'transactions'
  | 'networth'
  | 'investments'
  | 'mortgage'
  | 'paystubs'
  | 'taxes'
  | 'bills'
  | 'documents'
  | 'budgets'
  | 'settings';

export type SettingsTabKey = 'general' | 'categories' | 'rules' | 'parsers' | 'integrations';

export interface BudgetsViewIntent {
  month?: string;
}

export type OverviewTimeframe = 'month' | '3m' | '6m' | 'ytd' | '12m' | 'all' | 'custom';

export interface OverviewViewState {
  timeframe: OverviewTimeframe;
  month: string;
  ytdYear: number;
  customStart: string;
  customEnd: string;
  chartMode: 'cashflow' | 'networth';
}

export interface TransactionsFilterIntent {
  search?: string;
  searchRegex?: boolean;
  merchant?: string;
  accountId?: string;
  categoryId?: string; // UUID or '__uncategorized__'
  documentId?: string;
  hasDocument?: 'all' | 'yes' | 'no';
  month?: string;
  fromDate?: string;
  toDate?: string;
  direction?: 'all' | 'expense' | 'income';
  includeTransfers?: boolean;
  includeExcluded?: boolean;
  minAmountCents?: number;
  maxAmountCents?: number;
  sortBy?: TransactionSortBy;
  chartMode?: TransactionChartMode;
  highlightTxId?: string;
  contextTitle?: string;
  contextSubtitle?: string;
  returnTo?: PageKey;
  returnLabel?: string;
}

export type BillsFilterStatus =
  | 'all'
  | 'due'
  | 'paid'
  | 'upcoming'
  | 'overdue'
  | 'awaiting'
  | 'not_due'
  | 'anomalies';

export interface NetWorthViewIntent {
  months?: 6 | 12 | 24 | 0; // 0 = all history
  section?: 'kpis' | 'chart' | 'accounts';
  highlightAccountId?: string;
}

export interface MortgageViewIntent {
  section?: 'kpis' | 'equity' | 'chart' | 'calculator' | 'history';
}

export interface InvestmentsViewIntent {
  section?:
    | 'kpis'
    | 'accounts'
    | 'performance'
    | 'holdings'
    | 'allocation'
    | 'projections'
    | 'statements';
  accountId?: string;
}

export type DocumentsStatusTab = 'needs_review' | 'committed' | 'discarded' | 'all';

export interface DocumentsViewIntent {
  documentKind?: string;
  /** `staged` / `error` are accepted for deep links and land on the Needs Review tab. */
  status?: DocumentsStatusTab | 'staged' | 'error';
  search?: string;
  documentId?: string;
}

export interface BillsViewIntent {
  month?: string;
  filter?: BillsFilterStatus;
  showChart?: boolean;
  highlightBillId?: string;
}

export interface PaystubsViewIntent {
  year?: number;
  chartMode?: 'breakdown' | 'trend';
  section?: 'kpis' | 'chart' | 'history';
  highlightPaystubId?: string;
}

export type DashboardHighlightSection =
  | 'kpis'
  | 'chart'
  | 'categories'
  | 'budgets'
  | 'merchants'
  | 'bills'
  | 'timeframes';

export type UiNavigationAction =
  | {
      kind: 'dashboard';
      label: string;
      timeframe?: OverviewTimeframe;
      month?: string;
      ytd_year?: number;
      custom_start?: string;
      custom_end?: string;
      chart_mode?: 'cashflow' | 'networth';
      highlight?: DashboardHighlightSection;
    }
  | {
      kind: 'transactions';
      label: string;
      search?: string;
      merchant?: string;
      account_id?: string;
      category_id?: string;
      month?: string;
      from_date?: string;
      to_date?: string;
      direction?: 'all' | 'expense' | 'income';
      include_transfers?: boolean;
      include_excluded?: boolean;
      min_amount_cents?: number;
      max_amount_cents?: number;
      sort_by?: TransactionSortBy;
      chart_mode?: TransactionChartMode;
      highlight_tx_id?: string;
      context_title?: string;
      context_subtitle?: string;
    }
  | {
      kind: 'networth';
      label: string;
      months?: 6 | 12 | 24 | 0;
      section?: 'kpis' | 'chart' | 'accounts';
      highlight_account_id?: string;
    }
  | {
      kind: 'mortgage';
      label: string;
      section?: 'kpis' | 'equity' | 'chart' | 'calculator' | 'history';
    }
  | {
      kind: 'investments';
      label: string;
      section?:
        | 'kpis'
        | 'accounts'
        | 'performance'
        | 'holdings'
        | 'allocation'
        | 'projections'
        | 'statements';
      account_id?: string;
    }
  | {
      kind: 'documents';
      label: string;
      document_kind?: string;
      status?: 'staged' | 'committed' | 'error' | 'discarded';
      search?: string;
      document_id?: string;
    }
  | {
      kind: 'bills';
      label: string;
      month?: string;
      filter?: BillsFilterStatus;
      show_chart?: boolean;
      highlight_bill_id?: string;
    }
  | {
      kind: 'paystubs';
      label: string;
      year?: number;
      chart_mode?: 'breakdown' | 'trend';
      section?: 'kpis' | 'chart' | 'history';
      highlight_paystub_id?: string;
    }
  | {
      kind: 'taxes';
      label: string;
      year?: number;
      section?: 'kpis' | 'chart' | 'reconciliation' | 'returns' | 'w2s';
    }
  | {
      kind: 'budgets';
      label: string;
      month?: string;
    }
  | {
      /** Settings tabs for categorization rules, categories and parser profiles. */
      kind: 'rules';
      label: string;
      tab?: 'rules' | 'categories' | 'parsers';
      highlight_id?: string;
    }
  | {
      kind: 'inbox';
      label: string;
      status?: 'staged' | 'committed' | 'error';
      document_id?: string;
    };
