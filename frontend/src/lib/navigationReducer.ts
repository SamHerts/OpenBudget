import { currentMonthKey, monthEndDate, monthStartDate, shiftMonthKey } from './format';
import type {
  BillsViewIntent,
  BudgetsViewIntent,
  DocumentsViewIntent,
  InvestmentsViewIntent,
  MortgageViewIntent,
  NetWorthViewIntent,
  OverviewViewState,
  PageKey,
  PaystubsViewIntent,
  SettingsTabKey,
  TransactionsFilterIntent,
  UiNavigationAction,
} from './types';

export function defaultOverviewState(): OverviewViewState {
  const todayMonth = currentMonthKey();
  const currentYear = Number.parseInt(todayMonth.slice(0, 4), 10);
  return {
    timeframe: 'month',
    month: todayMonth,
    ytdYear: currentYear,
    customStart: monthStartDate(shiftMonthKey(todayMonth, -2)),
    customEnd: monthEndDate(todayMonth),
    chartMode: 'cashflow',
  };
}

export interface NavSnapshot {
  activePage: PageKey;
  overviewState: OverviewViewState;
  txIntent: TransactionsFilterIntent | null;
  netWorthIntent: NetWorthViewIntent | null;
  investmentsIntent: InvestmentsViewIntent | null;
  mortgageIntent: MortgageViewIntent | null;
  billsIntent: BillsViewIntent | null;
  paystubsIntent: PaystubsViewIntent | null;
  settingsTab: SettingsTabKey;
  budgetsIntent: BudgetsViewIntent | null;
  documentsIntent: DocumentsViewIntent | null;
}

export interface NavState extends NavSnapshot {
  intentVersion: number;
  undoStack: NavSnapshot[];
}

export type NavAction =
  | { type: 'NAVIGATE'; page: PageKey }
  | {
      type: 'SET_OVERVIEW';
      updater: OverviewViewState | ((prev: OverviewViewState) => OverviewViewState);
    }
  | { type: 'OPEN_TRANSACTIONS'; intent?: TransactionsFilterIntent }
  | { type: 'OPEN_BILLS'; month?: string }
  | { type: 'OPEN_SETTINGS'; tab?: SettingsTabKey }
  | { type: 'OPEN_BUDGETS'; month?: string }
  | { type: 'OPEN_DOCUMENTS'; intent?: DocumentsViewIntent }
  | { type: 'EXECUTE_AI_ACTION'; action: UiNavigationAction; recordUndo: boolean }
  | { type: 'UNDO' }
  | { type: 'RESET' };

export function createInitialNavState(): NavState {
  return {
    activePage: 'dashboard',
    overviewState: defaultOverviewState(),
    txIntent: null,
    netWorthIntent: null,
    investmentsIntent: null,
    mortgageIntent: null,
    billsIntent: null,
    paystubsIntent: null,
    settingsTab: 'general',
    budgetsIntent: null,
    documentsIntent: null,
    intentVersion: 0,
    undoStack: [],
  };
}

function takeSnapshot(state: NavState): NavSnapshot {
  return {
    activePage: state.activePage,
    overviewState: state.overviewState,
    txIntent: state.txIntent,
    netWorthIntent: state.netWorthIntent,
    investmentsIntent: state.investmentsIntent,
    mortgageIntent: state.mortgageIntent,
    billsIntent: state.billsIntent,
    paystubsIntent: state.paystubsIntent,
    settingsTab: state.settingsTab,
    budgetsIntent: state.budgetsIntent,
    documentsIntent: state.documentsIntent,
  };
}

export function spotlightTargetsForAction(action: UiNavigationAction): (string | undefined)[] {
  switch (action.kind) {
    case 'dashboard':
      return [
        action.highlight ? `dashboard-${action.highlight}` : undefined,
        action.chart_mode ? 'dashboard-chart' : undefined,
      ];
    case 'transactions':
      return [
        action.highlight_tx_id ? `tx-${action.highlight_tx_id}` : undefined,
        action.chart_mode && action.chart_mode !== 'none'
          ? 'transactions-chart'
          : 'transactions-summary',
      ];
    case 'networth':
      return [
        action.highlight_account_id ? `account-${action.highlight_account_id}` : undefined,
        action.section ? `networth-${action.section}` : 'networth-chart',
      ];
    case 'mortgage':
      return [action.section ? `mortgage-${action.section}` : 'mortgage-chart'];
    case 'investments':
      return [action.section ? `investments-${action.section}` : 'investments-kpis'];
    case 'documents':
    case 'inbox':
      return [
        action.document_id ? `document-${action.document_id}` : 'documents-list',
      ];
    case 'bills':
      return [
        action.highlight_bill_id ? `bill-${action.highlight_bill_id}` : undefined,
        action.show_chart ? 'bills-chart' : 'bills-list',
      ];
    case 'budgets':
      return ['budgets-summary'];
    case 'paystubs':
      return [
        action.highlight_paystub_id ? `paystub-${action.highlight_paystub_id}` : undefined,
        action.section ? `paystubs-${action.section}` : 'paystubs-chart',
      ];
    case 'taxes':
      return [
        action.year && action.section === 'reconciliation'
          ? `taxes-year-${action.year}`
          : undefined,
        action.section ? `taxes-${action.section}` : undefined,
        action.year ? `taxes-year-${action.year}` : 'taxes-chart',
      ];
    default:
      return [];
  }
}

export function navReducer(state: NavState, msg: NavAction): NavState {
  switch (msg.type) {
    case 'RESET':
      return createInitialNavState();

    case 'SET_OVERVIEW': {
      const nextOverview =
        typeof msg.updater === 'function' ? msg.updater(state.overviewState) : msg.updater;
      return { ...state, overviewState: nextOverview };
    }

    case 'NAVIGATE': {
      const next: NavState = { ...state, activePage: msg.page };
      if (msg.page === 'transactions') {
        next.txIntent = null;
        next.intentVersion = state.intentVersion + 1;
      } else if (msg.page === 'bills') {
        next.billsIntent = null;
        next.intentVersion = state.intentVersion + 1;
      } else if (msg.page === 'settings') {
        next.settingsTab = 'general';
        next.intentVersion = state.intentVersion + 1;
      } else if (msg.page === 'budgets') {
        next.budgetsIntent = null;
        next.intentVersion = state.intentVersion + 1;
      } else if (msg.page === 'documents') {
        next.documentsIntent = null;
        next.intentVersion = state.intentVersion + 1;
      } else if (msg.page === 'mortgage') {
        next.mortgageIntent = null;
        next.intentVersion = state.intentVersion + 1;
      } else if (msg.page === 'investments') {
        next.investmentsIntent = null;
        next.intentVersion = state.intentVersion + 1;
      }
      return next;
    }

    case 'OPEN_TRANSACTIONS':
      return {
        ...state,
        activePage: 'transactions',
        txIntent: msg.intent ?? null,
        intentVersion: state.intentVersion + 1,
      };

    case 'OPEN_BILLS':
      return {
        ...state,
        activePage: 'bills',
        billsIntent: msg.month ? { month: msg.month } : null,
        intentVersion: state.intentVersion + 1,
      };

    case 'OPEN_SETTINGS':
      return {
        ...state,
        activePage: 'settings',
        settingsTab: msg.tab ?? 'general',
        intentVersion: state.intentVersion + 1,
      };

    case 'OPEN_BUDGETS':
      return {
        ...state,
        activePage: 'budgets',
        budgetsIntent: msg.month ? { month: msg.month } : null,
        intentVersion: state.intentVersion + 1,
      };

    case 'OPEN_DOCUMENTS':
      return {
        ...state,
        activePage: 'documents',
        documentsIntent: msg.intent ?? null,
        intentVersion: state.intentVersion + 1,
      };

    case 'UNDO': {
      if (state.undoStack.length === 0) return state;
      const last = state.undoStack[state.undoStack.length - 1];
      return {
        ...last,
        intentVersion: state.intentVersion + 1,
        undoStack: state.undoStack.slice(0, -1),
      };
    }

    case 'EXECUTE_AI_ACTION': {
      const undoStack = msg.recordUndo
        ? [...state.undoStack.slice(-9), takeSnapshot(state)]
        : state.undoStack;
      const { action } = msg;
      const nextVersion = state.intentVersion + 1;

      switch (action.kind) {
        case 'dashboard':
          return {
            ...state,
            undoStack,
            activePage: 'dashboard',
            overviewState: {
              ...state.overviewState,
              timeframe: action.timeframe ?? state.overviewState.timeframe,
              month: action.month ?? state.overviewState.month,
              ytdYear: action.ytd_year ?? state.overviewState.ytdYear,
              customStart: action.custom_start ?? state.overviewState.customStart,
              customEnd: action.custom_end ?? state.overviewState.customEnd,
              chartMode: action.chart_mode ?? state.overviewState.chartMode,
            },
          };
        case 'transactions':
          return {
            ...state,
            undoStack,
            activePage: 'transactions',
            intentVersion: nextVersion,
            txIntent: {
              search: action.search,
              merchant: action.merchant,
              accountId: action.account_id,
              categoryId: action.category_id,
              month: action.month,
              fromDate: action.from_date,
              toDate: action.to_date,
              direction: action.direction,
              includeTransfers: action.include_transfers ?? false,
              includeExcluded: action.include_excluded ?? true,
              minAmountCents: action.min_amount_cents,
              maxAmountCents: action.max_amount_cents,
              sortBy: action.sort_by,
              chartMode: action.chart_mode,
              highlightTxId: action.highlight_tx_id,
              contextTitle: action.context_title ?? action.label,
              contextSubtitle: action.context_subtitle,
            },
          };
        case 'networth':
          return {
            ...state,
            undoStack,
            activePage: 'networth',
            intentVersion: nextVersion,
            netWorthIntent: {
              months: action.months,
              section: action.section,
              highlightAccountId: action.highlight_account_id,
            },
          };
        case 'mortgage':
          return {
            ...state,
            undoStack,
            activePage: 'mortgage',
            intentVersion: nextVersion,
            mortgageIntent: {
              section: action.section,
            },
          };
        case 'investments':
          return {
            ...state,
            undoStack,
            activePage: 'investments',
            intentVersion: nextVersion,
            investmentsIntent: {
              section: action.section,
              accountId: action.account_id,
            },
          };
        case 'documents':
          return {
            ...state,
            undoStack,
            activePage: 'documents',
            intentVersion: nextVersion,
            documentsIntent: {
              documentKind: action.document_kind,
              status: action.status,
              search: action.search,
              documentId: action.document_id,
            },
          };
        case 'bills':
          return {
            ...state,
            undoStack,
            activePage: 'bills',
            intentVersion: nextVersion,
            billsIntent: {
              month: action.month,
              filter: action.filter,
              showChart: action.show_chart,
              highlightBillId: action.highlight_bill_id,
            },
          };
        case 'paystubs':
          return {
            ...state,
            undoStack,
            activePage: 'paystubs',
            intentVersion: nextVersion,
            paystubsIntent: {
              year: action.year,
              chartMode: action.chart_mode,
              section: action.section,
              highlightPaystubId: action.highlight_paystub_id,
            },
          };
        case 'taxes':
          return {
            ...state,
            undoStack,
            activePage: 'taxes',
          };
        case 'budgets':
          return {
            ...state,
            undoStack,
            activePage: 'budgets',
            intentVersion: nextVersion,
            budgetsIntent: { month: action.month },
          };
        case 'rules':
          return {
            ...state,
            undoStack,
            activePage: 'settings',
            intentVersion: nextVersion,
            settingsTab: action.tab ?? 'rules',
          };
        case 'inbox':
          // The review queue lives on the Documents page.
          return {
            ...state,
            undoStack,
            activePage: 'documents',
            intentVersion: nextVersion,
            documentsIntent: {
              status: action.status ?? 'needs_review',
              documentId: action.document_id,
            },
          };
      }
    }
  }
}
