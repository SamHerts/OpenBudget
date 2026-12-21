import { useCallback, useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { useAiStatus } from '../../lib/aiContext';
import type { CategorizationRule, Category, ParserProfile } from '../../lib/types';
import { CategoriesTab } from './CategoriesTab';
import { ParsersTab } from './ParsersTab';
import { RulesTab } from './RulesTab';

interface LedgerSetupTabsProps {
  tab: 'categories' | 'rules' | 'parsers';
  onNotice: (msg: string | null) => void;
}

/** Settings tabs that shape how the ledger is categorized and imported. */
export function LedgerSetupTabs({ tab, onNotice }: LedgerSetupTabsProps) {
  const { aiStatus } = useAiStatus();
  const [rules, setRules] = useState<CategorizationRule[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [profiles, setProfiles] = useState<ParserProfile[]>([]);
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
      setError(err instanceof Error ? err.message : 'Failed loading settings');
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <div className="space-y-4">
      {error && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-400">
          {error}
        </div>
      )}

      {tab === 'categories' && (
        <CategoriesTab
          categories={categories}
          onReload={load}
          onNotice={onNotice}
          onError={setError}
        />
      )}

      {tab === 'rules' && (
        <RulesTab
          rules={rules}
          categories={categories}
          aiStatus={aiStatus}
          onReload={load}
          onNotice={onNotice}
          onError={setError}
        />
      )}

      {tab === 'parsers' && (
        <ParsersTab
          profiles={profiles}
          onReload={load}
          onNotice={onNotice}
          onError={setError}
        />
      )}
    </div>
  );
}
