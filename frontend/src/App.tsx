import { Suspense, lazy, useCallback, useEffect, useMemo, useReducer, useRef, useState } from 'react';
import { api } from './lib/api';
import { AiStatusContext } from './lib/aiContext';
import { currentMonthKey } from './lib/format';
import {
  createInitialNavState,
  navReducer,
  spotlightTargetsForAction,
} from './lib/navigationReducer';
import { triggerAiSpotlight } from './lib/spotlight';
import type {
  AiStatus,
  AuthStatus,
  DocumentsViewIntent,
  InboxViewIntent,
  OverviewViewState,
  PageKey,
  RulesTabKey,
  TransactionsFilterIntent,
  UiContextSnapshot,
  UiNavigationAction,
  User,
} from './lib/types';
import { Layout } from './components/Layout';
import { AuthPage } from './pages/AuthPage';

const AiAssistantDrawer = lazy(() =>
  import('./components/AiAssistantDrawer').then((m) => ({ default: m.AiAssistantDrawer }))
);
const DashboardPage = lazy(() =>
  import('./pages/DashboardPage').then((m) => ({ default: m.DashboardPage }))
);
const InboxPage = lazy(() => import('./pages/InboxPage').then((m) => ({ default: m.InboxPage })));
const TransactionsPage = lazy(() =>
  import('./pages/TransactionsPage').then((m) => ({ default: m.TransactionsPage }))
);
const NetWorthPage = lazy(() =>
  import('./pages/NetWorthPage').then((m) => ({ default: m.NetWorthPage }))
);
const InvestmentsPage = lazy(() =>
  import('./pages/InvestmentsPage').then((m) => ({ default: m.InvestmentsPage }))
);
const MortgagePage = lazy(() =>
  import('./pages/MortgagePage').then((m) => ({ default: m.MortgagePage }))
);
const PaystubsPage = lazy(() =>
  import('./pages/PaystubsPage').then((m) => ({ default: m.PaystubsPage }))
);
const TaxesPage = lazy(() => import('./pages/TaxesPage').then((m) => ({ default: m.TaxesPage })));
const BillsPage = lazy(() => import('./pages/BillsPage').then((m) => ({ default: m.BillsPage })));
const DocumentsPage = lazy(() =>
  import('./pages/DocumentsPage').then((m) => ({ default: m.DocumentsPage }))
);
const RulesPage = lazy(() => import('./pages/RulesPage').then((m) => ({ default: m.RulesPage })));
const SettingsPage = lazy(() =>
  import('./pages/SettingsPage').then((m) => ({ default: m.SettingsPage }))
);

function PageLoadingFallback() {
  return (
    <div className="flex min-h-[280px] items-center justify-center text-slate-400">
      <div className="h-7 w-7 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
    </div>
  );
}

export function App() {
  const [auth, setAuth] = useState<AuthStatus | null>(null);
  const [nav, dispatchNav] = useReducer(navReducer, undefined, createInitialNavState);

  const [pendingInboxCount, setPendingInboxCount] = useState(0);
  const [aiStatus, setAiStatus] = useState<AiStatus | null>(null);
  const [aiOpen, setAiOpen] = useState(false);
  const [hasOpenedAi, setHasOpenedAi] = useState(false);
  const [autoNavigate, setAutoNavigate] = useState(true);

  // Live screen context reported back to the AI Assistant
  const [activeTxFilters, setActiveTxFilters] =
    useState<UiContextSnapshot['transactions_filter']>(undefined);
  const [activeBillsMonth, setActiveBillsMonth] = useState<string>(currentMonthKey);
  const [activePaystubsYear, setActivePaystubsYear] = useState<number>(() =>
    new Date().getFullYear()
  );

  const spotlightCleanupRef = useRef<(() => void) | null>(null);

  const [darkMode, setDarkMode] = useState(() => {
    const saved = localStorage.getItem('homebudget-theme');
    return saved ? saved === 'dark' : true;
  });

  useEffect(() => {
    document.documentElement.classList.toggle('dark', darkMode);
    localStorage.setItem('homebudget-theme', darkMode ? 'dark' : 'light');
  }, [darkMode]);

  // Global Cmd/Ctrl+K shortcut to toggle AI Assistant drawer, Esc to close
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setAiOpen((prev) => {
          const next = !prev;
          if (next) setHasOpenedAi(true);
          return next;
        });
      } else if (e.key === 'Escape' && aiOpen) {
        setAiOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [aiOpen]);

  const refreshAiStatus = useCallback(async () => {
    try {
      const ai = await api.aiStatus();
      setAiStatus(ai);
    } catch {
      // ignore if unauthenticated
    }
  }, []);

  const refreshShellState = useCallback(async () => {
    try {
      const [staged, ai] = await Promise.all([api.listDocuments('staged'), api.aiStatus()]);
      setPendingInboxCount(staged.length);
      setAiStatus(ai);
    } catch {
      // ignore if unauthenticated
    }
  }, []);

  useEffect(() => {
    void api.authStatus().then((st) => {
      setAuth(st);
      if (st.authenticated) void refreshShellState();
    });
  }, [refreshShellState]);

  const handleAuthenticated = (user: User) => {
    setAuth({ needs_setup: false, authenticated: true, user });
    void refreshShellState();
  };

  const handleLogout = async () => {
    await api.logout();
    setAuth({ needs_setup: false, authenticated: false, user: null });
    setAiOpen(false);
    setHasOpenedAi(false);
    setAiStatus(null);
    dispatchNav({ type: 'RESET' });
  };

  const handleNavigate = useCallback((page: PageKey) => {
    dispatchNav({ type: 'NAVIGATE', page });
  }, []);

  const handleChangeOverview = useCallback(
    (updater: OverviewViewState | ((prev: OverviewViewState) => OverviewViewState)) => {
      dispatchNav({ type: 'SET_OVERVIEW', updater });
    },
    []
  );

  const openTransactions = useCallback((intent?: TransactionsFilterIntent) => {
    dispatchNav({ type: 'OPEN_TRANSACTIONS', intent });
  }, []);

  const openBills = useCallback((month?: string) => {
    dispatchNav({ type: 'OPEN_BILLS', month });
  }, []);

  const openRules = useCallback((tab: RulesTabKey = 'rules') => {
    dispatchNav({ type: 'OPEN_RULES', tab });
  }, []);

  const openInbox = useCallback((intent?: InboxViewIntent) => {
    dispatchNav({ type: 'OPEN_INBOX', intent });
  }, []);

  const openDocuments = useCallback((intent?: DocumentsViewIntent) => {
    dispatchNav({ type: 'OPEN_DOCUMENTS', intent });
  }, []);

  const runSpotlight = useCallback((targets: (string | undefined | null)[]) => {
    spotlightCleanupRef.current?.();
    spotlightCleanupRef.current = triggerAiSpotlight(targets);
  }, []);

  const executeNavigationAction = useCallback(
    (action: UiNavigationAction, isAuto: boolean) => {
      dispatchNav({ type: 'EXECUTE_AI_ACTION', action, recordUndo: isAuto });
      const targets = spotlightTargetsForAction(action);
      if (targets.length > 0) runSpotlight(targets);
    },
    [runSpotlight]
  );

  const handleUndoNavigation = useCallback(() => {
    dispatchNav({ type: 'UNDO' });
  }, []);

  const uiContext: UiContextSnapshot = useMemo(
    () => ({
      active_page: nav.activePage,
      overview: {
        timeframe: nav.overviewState.timeframe,
        month: nav.overviewState.month,
        ytd_year: nav.overviewState.ytdYear,
        custom_start: nav.overviewState.customStart,
        custom_end: nav.overviewState.customEnd,
        chart_mode: nav.overviewState.chartMode,
      },
      transactions_filter: nav.activePage === 'transactions' ? activeTxFilters : undefined,
      bills_month: activeBillsMonth,
      paystubs_year: activePaystubsYear,
    }),
    [nav.activePage, nav.overviewState, activeTxFilters, activeBillsMonth, activePaystubsYear]
  );

  const aiContextValue = useMemo(
    () => ({ aiStatus, setAiStatus, refreshAiStatus }),
    [aiStatus, refreshAiStatus]
  );

  if (!auth) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-slate-950 text-slate-400">
        <div className="h-8 w-8 animate-spin rounded-full border-2 border-indigo-500 border-t-transparent" />
      </div>
    );
  }

  if (!auth.authenticated || !auth.user) {
    return <AuthPage needsSetup={auth.needs_setup} onAuthenticated={handleAuthenticated} />;
  }

  return (
    <AiStatusContext.Provider value={aiContextValue}>
      <Layout
        activePage={nav.activePage}
        onNavigate={handleNavigate}
        pendingInboxCount={pendingInboxCount}
        user={auth.user}
        darkMode={darkMode}
        onToggleTheme={() => setDarkMode((d) => !d)}
        onLogout={handleLogout}
        aiOpen={aiOpen}
        aiEnabled={!!aiStatus?.enabled}
        onToggleAi={() => {
          setAiOpen((prev) => {
            const next = !prev;
            if (next) {
              setHasOpenedAi(true);
              void refreshShellState();
            }
            return next;
          });
        }}
        rightPanel={
          hasOpenedAi ? (
            <Suspense fallback={null}>
              <AiAssistantDrawer
                open={aiOpen}
                onClose={() => setAiOpen(false)}
                aiStatus={aiStatus}
                uiContext={uiContext}
                autoNavigate={autoNavigate}
                onToggleAutoNavigate={() => setAutoNavigate((a) => !a)}
                canUndoNavigation={nav.undoStack.length > 0}
                onUndoNavigation={handleUndoNavigation}
                onExecuteNavigation={executeNavigationAction}
                onOpenSettings={() => {
                  dispatchNav({ type: 'NAVIGATE', page: 'settings' });
                  runSpotlight(['settings-ai']);
                }}
              />
            </Suspense>
          ) : null
        }
      >
        <Suspense fallback={<PageLoadingFallback />}>
          {nav.activePage === 'dashboard' && (
            <DashboardPage
              viewState={nav.overviewState}
              onChangeViewState={handleChangeOverview}
              onNavigate={handleNavigate}
              onOpenTransactions={openTransactions}
              onOpenBills={openBills}
              onOpenRules={openRules}
              onDataChanged={refreshShellState}
            />
          )}
          {nav.activePage === 'inbox' && (
            <InboxPage
              initialStatus={nav.inboxIntent?.status}
              initialDocumentId={nav.inboxIntent?.documentId}
              intentVersion={nav.intentVersion}
              onDataChanged={refreshShellState}
            />
          )}
          {nav.activePage === 'transactions' && (
            <TransactionsPage
              filterIntent={nav.txIntent}
              intentVersion={nav.intentVersion}
              onNavigate={handleNavigate}
              onFiltersChanged={setActiveTxFilters}
            />
          )}
          {nav.activePage === 'networth' && (
            <NetWorthPage
              viewIntent={nav.netWorthIntent}
              intentVersion={nav.intentVersion}
              onOpenTransactions={openTransactions}
            />
          )}
          {nav.activePage === 'investments' && (
            <InvestmentsPage
              viewIntent={nav.investmentsIntent}
              intentVersion={nav.intentVersion}
              onOpenDocuments={openDocuments}
              onNavigate={handleNavigate}
            />
          )}
          {nav.activePage === 'mortgage' && (
            <MortgagePage
              onOpenTransactions={openTransactions}
              onOpenDocuments={openDocuments}
              onNavigate={handleNavigate}
            />
          )}
          {nav.activePage === 'paystubs' && (
            <PaystubsPage
              viewIntent={nav.paystubsIntent}
              intentVersion={nav.intentVersion}
              onYearChanged={setActivePaystubsYear}
            />
          )}
          {nav.activePage === 'taxes' && <TaxesPage />}
          {nav.activePage === 'bills' && (
            <BillsPage
              viewIntent={nav.billsIntent}
              intentVersion={nav.intentVersion}
              onMonthChanged={setActiveBillsMonth}
              onOpenTransactions={openTransactions}
            />
          )}
          {nav.activePage === 'documents' && (
            <DocumentsPage
              viewIntent={nav.documentsIntent}
              intentVersion={nav.intentVersion}
              onOpenTransactions={openTransactions}
              onOpenInbox={openInbox}
              onNavigate={handleNavigate}
              onDataChanged={refreshShellState}
            />
          )}
          {nav.activePage === 'rules' && (
            <RulesPage initialTab={nav.rulesTab} intentVersion={nav.intentVersion} />
          )}
          {nav.activePage === 'settings' && <SettingsPage onDataChanged={refreshShellState} />}
        </Suspense>
      </Layout>
    </AiStatusContext.Provider>
  );
}

export default App;
