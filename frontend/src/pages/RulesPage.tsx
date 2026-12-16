import { useCallback, useEffect, useState } from 'react';
import { api } from '../lib/api';
import { useAiStatus } from '../lib/aiContext';
import type { CategorizationRule, Category, ParserProfile, RulesTabKey } from '../lib/types';
import { RulesTab } from '../components/rules/RulesTab';
import { BudgetsTab } from '../components/rules/BudgetsTab';
import { ParsersTab } from '../components/rules/ParsersTab';

interface RulesPageProps {
  initialTab?: RulesTabKey;
  intentVersion?: number;
}

export function RulesPage({ initialTab = 'rules', intentVersion = 0 }: RulesPageProps) {
  const { aiStatus } = useAiStatus();
  const [tab, setTab] = useState<RulesTabKey>(initialTab);

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab, intentVersion]);

  const [rules, setRules] = useState<CategorizationRule[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [profiles, setProfiles] = useState<ParserProfile[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [r, c, p] = await Promise.all([
        api.listRules(),
        api.listCategories(),
        api.listParserProfiles(),
      ]);
      setRules(r);
      setCategories(c);
      setProfiles(p);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading rules & budgets');
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Rules, Budgets &amp; Parser Profiles</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Configure deterministic auto-categorization, monthly budgets, and saved CSV/PDF parsers
          </p>
        </div>

        <div className="flex gap-1 rounded-xl border border-slate-200 bg-white p-1 dark:border-slate-800 dark:bg-slate-900">
          {(
            [
              ['rules', 'Categorization Rules'],
              ['budgets', 'Categories & Budgets'],
              ['parsers', 'Parser Profiles'],
            ] as const
          ).map(([k, label]) => (
            <button
              key={k}
              onClick={() => setTab(k)}
              className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                tab === k
                  ? 'bg-indigo-600 text-white'
                  : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {notice && (
        <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-400">
          {notice}
        </div>
      )}

      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-400">
          {error}
        </div>
      )}

      {tab === 'rules' && (
        <RulesTab
          rules={rules}
          categories={categories}
          aiStatus={aiStatus}
          onReload={load}
          onNotice={setNotice}
          onError={setError}
        />
      )}

      {tab === 'budgets' && (
        <BudgetsTab
          categories={categories}
          onReload={load}
          onNotice={setNotice}
          onError={setError}
        />
      )}

      {tab === 'parsers' && (
        <ParsersTab
          profiles={profiles}
          onReload={load}
          onNotice={setNotice}
          onError={setError}
        />
      )}
    </div>
  );
}
