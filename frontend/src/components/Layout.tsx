import React, { useState } from 'react';
import {
  ArrowLeftRight,
  CalendarClock,
  FileSpreadsheet,
  FolderOpen,
  Home,
  Inbox,
  Landmark,
  LayoutDashboard,
  LogOut,
  Menu,
  Moon,
  PieChart,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Sun,
  TrendingUp,
  Upload,
  Wallet,
  X,
} from 'lucide-react';
import type { PageKey, User } from '../lib/types';

export type { PageKey };

interface LayoutProps {
  activePage: PageKey;
  onNavigate: (page: PageKey) => void;
  pendingInboxCount: number;
  user: User;
  darkMode: boolean;
  onToggleTheme: () => void;
  onLogout: () => void;
  aiOpen: boolean;
  aiEnabled: boolean;
  onToggleAi: () => void;
  rightPanel?: React.ReactNode;
  children: React.ReactNode;
}

const navItems: { key: PageKey; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { key: 'dashboard', label: 'Overview', icon: LayoutDashboard },
  { key: 'inbox', label: 'Inbox', icon: Inbox },
  { key: 'transactions', label: 'Transactions', icon: ArrowLeftRight },
  { key: 'networth', label: 'Net Worth', icon: TrendingUp },
  { key: 'investments', label: 'Investments', icon: PieChart },
  { key: 'mortgage', label: 'Mortgage', icon: Home },
  { key: 'paystubs', label: 'Paystubs', icon: FileSpreadsheet },
  { key: 'taxes', label: 'Taxes', icon: Landmark },
  { key: 'bills', label: 'Recurring Bills', icon: CalendarClock },
  { key: 'documents', label: 'Source Documents', icon: FolderOpen },
  { key: 'rules', label: 'Rules & Budgets', icon: SlidersHorizontal },
  { key: 'settings', label: 'Settings', icon: Settings },
];

export function Layout({
  activePage,
  onNavigate,
  pendingInboxCount,
  user,
  darkMode,
  onToggleTheme,
  onLogout,
  aiOpen,
  aiEnabled,
  onToggleAi,
  rightPanel,
  children,
}: LayoutProps) {
  const [mobileOpen, setMobileOpen] = useState(false);

  const sidebarContent = (
    <div className="flex h-full flex-col">
      <div className="flex items-center gap-3 px-4 py-5">
        <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-gradient-to-br from-indigo-500 to-emerald-500 text-white shadow-lg shadow-indigo-500/20">
          <Wallet className="h-5 w-5" />
        </div>
        <div>
          <div className="text-base font-bold tracking-tight text-slate-900 dark:text-white">
            HomeBudget
          </div>
          <div className="text-[11px] font-medium text-slate-500 dark:text-slate-400">
            {typeof window !== 'undefined' ? window.location.host : 'Personal Finance'}
          </div>
        </div>
      </div>

      <div className="space-y-2 px-3 pb-3">
        <button
          onClick={() => {
            onNavigate('inbox');
            setMobileOpen(false);
          }}
          className="flex w-full items-center justify-center gap-2 rounded-xl bg-indigo-600 px-3 py-2.5 text-sm font-semibold text-white shadow-sm shadow-indigo-600/30 transition hover:bg-indigo-500"
        >
          <Upload className="h-4 w-4" />
          Drop Statements
        </button>
        <button
          type="button"
          onClick={() => {
            onToggleAi();
            setMobileOpen(false);
          }}
          className={`flex w-full items-center justify-between rounded-xl border px-3 py-2 text-xs font-semibold transition ${
            aiOpen
              ? 'border-indigo-500/50 bg-indigo-500/15 text-indigo-600 dark:text-indigo-300'
              : 'border-slate-200 bg-slate-50 text-slate-700 hover:border-indigo-500/40 hover:text-indigo-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-200 dark:hover:text-indigo-300'
          }`}
        >
          <span className="flex items-center gap-2">
            <Sparkles className={`h-3.5 w-3.5 ${aiEnabled ? 'text-indigo-400' : 'text-slate-400'}`} />
            Ask AI Assistant
          </span>
          <kbd className="rounded bg-slate-200/80 px-1.5 py-0.5 font-mono text-[10px] text-slate-500 dark:bg-slate-800 dark:text-slate-400">
            ⌘K
          </kbd>
        </button>
      </div>

      <nav className="flex-1 space-y-1 overflow-y-auto px-3 py-2">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activePage === item.key;
          return (
            <button
              key={item.key}
              onClick={() => {
                onNavigate(item.key);
                setMobileOpen(false);
              }}
              className={`flex w-full items-center justify-between rounded-xl px-3 py-2.5 text-sm font-medium transition ${
                active
                  ? 'bg-indigo-500/12 text-indigo-600 dark:bg-indigo-500/15 dark:text-indigo-300'
                  : 'text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800/70 dark:hover:text-slate-100'
              }`}
            >
              <span className="flex items-center gap-3">
                <Icon className="h-4 w-4" />
                {item.label}
              </span>
              {item.key === 'inbox' && pendingInboxCount > 0 && (
                <span className="rounded-full bg-indigo-600 px-2 py-0.5 text-[11px] font-semibold text-white">
                  {pendingInboxCount}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="border-t border-slate-200 p-3 dark:border-slate-800/80">
        <div className="mb-2 flex items-center justify-between rounded-xl bg-slate-100/80 px-3 py-2 dark:bg-slate-900">
          <div className="min-w-0">
            <div className="truncate text-xs font-semibold text-slate-900 dark:text-slate-100">
              {user.display_name}
            </div>
            <div className="truncate text-[11px] text-slate-500">@{user.username}</div>
          </div>
          <div className="flex items-center gap-1">
            <button
              onClick={onToggleTheme}
              title="Toggle theme"
              className="rounded-lg p-1.5 text-slate-500 transition hover:bg-slate-200 dark:text-slate-400 dark:hover:bg-slate-800"
            >
              {darkMode ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>
            <button
              onClick={onLogout}
              title="Sign out"
              className="rounded-lg p-1.5 text-slate-500 transition hover:bg-rose-500/10 hover:text-rose-500 dark:text-slate-400"
            >
              <LogOut className="h-4 w-4" />
            </button>
          </div>
        </div>
      </div>
    </div>
  );

  return (
    <div className="flex min-h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {/* Desktop sidebar */}
      <aside className="hidden w-64 shrink-0 border-r border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-950 lg:block">
        <div className="sticky top-0 h-screen">{sidebarContent}</div>
      </aside>

      {/* Mobile drawer */}
      {mobileOpen && (
        <div className="fixed inset-0 z-50 flex lg:hidden">
          <div
            className="fixed inset-0 bg-slate-950/70 backdrop-blur-xs"
            onClick={() => setMobileOpen(false)}
          />
          <aside className="relative z-10 w-64 bg-white shadow-2xl dark:bg-slate-950">
            <button
              onClick={() => setMobileOpen(false)}
              className="absolute right-3 top-4 rounded-lg p-1.5 text-slate-400"
            >
              <X className="h-5 w-5" />
            </button>
            {sidebarContent}
          </aside>
        </div>
      )}

      {/* Main content */}
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex items-center justify-between border-b border-slate-200/80 bg-white/80 px-4 py-3 backdrop-blur-md dark:border-slate-800/80 dark:bg-slate-950/80 lg:hidden">
          <button
            onClick={() => setMobileOpen(true)}
            className="rounded-lg p-2 text-slate-600 dark:text-slate-300"
          >
            <Menu className="h-5 w-5" />
          </button>
          <span className="font-semibold">HomeBudget</span>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={onToggleAi}
              title="Ask AI Assistant"
              className={`rounded-lg p-2 transition ${
                aiOpen
                  ? 'bg-indigo-500/15 text-indigo-400'
                  : 'text-slate-600 dark:text-slate-300'
              }`}
            >
              <Sparkles className="h-4 w-4" />
            </button>
            <button
              onClick={onToggleTheme}
              className="rounded-lg p-2 text-slate-600 dark:text-slate-300"
            >
              {darkMode ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>
          </div>
        </header>

        <main className="mx-auto w-full max-w-7xl flex-1 p-4 sm:p-6 lg:p-8">{children}</main>
      </div>

      {rightPanel}
    </div>
  );
}
