import type {
  TransactionChartMode,
  TransactionsFilterIntent,
  TransactionSortBy,
} from '../../lib/types';

export interface TxFilterState {
  search: string;
  searchRegex: boolean;
  merchant: string;
  accountId: string;
  categoryId: string;
  documentId: string;
  hasDocument: 'all' | 'yes' | 'no';
  month: string;
  fromDate: string;
  toDate: string;
  direction: 'all' | 'expense' | 'income';
  includeTransfers: boolean;
  includeExcluded: boolean;
  minAmountCents: number | null;
  maxAmountCents: number | null;
  sortBy: TransactionSortBy;
  chartMode: TransactionChartMode;
  offset: number;
}

export type TxFilterAction =
  | { type: 'APPLY_INTENT'; intent?: TransactionsFilterIntent | null }
  | { type: 'RESET' }
  | { type: 'SET'; patch: Partial<Omit<TxFilterState, 'offset'>> }
  | { type: 'SET_MONTH'; month: string }
  | { type: 'SET_DATE_RANGE'; fromDate?: string; toDate?: string }
  | { type: 'SET_CHART_MODE'; chartMode: TransactionChartMode }
  | { type: 'SET_OFFSET'; offset: number };

export function createFilterStateFromIntent(
  intent?: TransactionsFilterIntent | null
): TxFilterState {
  return {
    search: intent?.search ?? '',
    searchRegex: intent?.searchRegex ?? false,
    merchant: intent?.merchant ?? '',
    accountId: intent?.accountId ?? '',
    categoryId: intent?.categoryId ?? '',
    documentId: intent?.documentId ?? '',
    hasDocument: intent?.hasDocument ?? 'all',
    month: intent?.month ?? '',
    fromDate: intent?.fromDate ?? '',
    toDate: intent?.toDate ?? '',
    direction: intent?.direction ?? 'all',
    includeTransfers: intent?.includeTransfers ?? true,
    includeExcluded: intent?.includeExcluded ?? true,
    minAmountCents: intent?.minAmountCents ?? null,
    maxAmountCents: intent?.maxAmountCents ?? null,
    sortBy: intent?.sortBy ?? 'date_desc',
    chartMode: intent?.chartMode ?? 'none',
    offset: 0,
  };
}

export function txFilterReducer(state: TxFilterState, action: TxFilterAction): TxFilterState {
  switch (action.type) {
    case 'APPLY_INTENT':
      return createFilterStateFromIntent(action.intent);
    case 'RESET':
      return {
        ...createFilterStateFromIntent(null),
        chartMode: state.chartMode,
      };
    case 'SET':
      return { ...state, ...action.patch, offset: 0 };
    case 'SET_MONTH':
      return {
        ...state,
        month: action.month,
        fromDate: action.month ? '' : state.fromDate,
        toDate: action.month ? '' : state.toDate,
        offset: 0,
      };
    case 'SET_DATE_RANGE': {
      const nextFrom = action.fromDate !== undefined ? action.fromDate : state.fromDate;
      const nextTo = action.toDate !== undefined ? action.toDate : state.toDate;
      return {
        ...state,
        fromDate: nextFrom,
        toDate: nextTo,
        month: nextFrom || nextTo ? '' : state.month,
        offset: 0,
      };
    }
    case 'SET_CHART_MODE':
      return { ...state, chartMode: action.chartMode };
    case 'SET_OFFSET':
      return { ...state, offset: Math.max(0, action.offset) };
  }
}

export function hasActiveTxFilters(filters: TxFilterState): boolean {
  return (
    !!filters.search ||
    filters.searchRegex ||
    !!filters.merchant ||
    !!filters.accountId ||
    !!filters.categoryId ||
    !!filters.documentId ||
    filters.hasDocument !== 'all' ||
    !!filters.month ||
    !!filters.fromDate ||
    !!filters.toDate ||
    filters.minAmountCents !== null ||
    filters.maxAmountCents !== null ||
    filters.sortBy !== 'date_desc' ||
    filters.direction !== 'all' ||
    !filters.includeTransfers ||
    !filters.includeExcluded
  );
}
