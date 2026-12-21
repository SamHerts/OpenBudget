import React, { useMemo, useState } from 'react';
import { Check, Pencil, Play, Plus, Power, Sparkles, Trash2, X } from 'lucide-react';
import { api } from '../../lib/api';
import type {
  AiStatus,
  CategorizationRule,
  Category,
  CategorySuggestion,
} from '../../lib/types';
import { Modal } from '../Modal';
import { IntegerInput } from '../MoneyInput';

interface EditRuleForm {
  id: string;
  name: string;
  priority: number;
  match_field: 'any' | 'merchant' | 'description';
  match_type: 'contains' | 'starts_with' | 'exact' | 'regex';
  match_pattern: string;
  set_category_id: string;
  set_merchant: string;
  set_is_transfer: 'unchanged' | 'transfer' | 'non_transfer';
  is_active: boolean;
}

function testPatternMatch(
  matchType: EditRuleForm['match_type'],
  pattern: string,
  sample: string
): { valid: boolean; matched: boolean; error?: string } {
  const pat = pattern.trim();
  if (!pat) return { valid: false, matched: false, error: 'Pattern cannot be empty' };
  if (matchType === 'regex') {
    let source = pat;
    let flags = '';
    if (source.startsWith('(?i)')) {
      source = source.slice(4);
      flags = 'i';
    }
    try {
      const re = new RegExp(source, flags);
      return { valid: true, matched: sample.trim() ? re.test(sample) : false };
    } catch (err) {
      return {
        valid: false,
        matched: false,
        error: err instanceof Error ? err.message : 'Invalid regex',
      };
    }
  }
  if (!sample.trim()) return { valid: true, matched: false };
  const s = sample.toLowerCase();
  const p = pat.toLowerCase();
  const matched =
    matchType === 'contains'
      ? s.includes(p)
      : matchType === 'starts_with'
        ? s.startsWith(p)
        : s === p;
  return { valid: true, matched };
}

interface RulesTabProps {
  rules: CategorizationRule[];
  categories: Category[];
  aiStatus: AiStatus | null;
  onReload: () => Promise<void>;
  onNotice: (msg: string | null) => void;
  onError: (msg: string | null) => void;
}

export function RulesTab({
  rules,
  categories,
  aiStatus,
  onReload,
  onNotice,
  onError,
}: RulesTabProps) {
  const [suggestions, setSuggestions] = useState<CategorySuggestion[]>([]);
  const [editRule, setEditRule] = useState<EditRuleForm | null>(null);
  const [sampleInput, setSampleInput] = useState('');
  const [savingRule, setSavingRule] = useState(false);
  const [creatingRule, setCreatingRule] = useState(false);
  const [applyingAll, setApplyingAll] = useState(false);
  const [loadingSuggestions, setLoadingSuggestions] = useState(false);

  const [ruleForm, setRuleForm] = useState({
    name: '',
    match_type: 'contains',
    match_pattern: '',
    set_category_id: '',
    set_merchant: '',
    set_is_transfer: false,
  });

  const patternPreview = useMemo(() => {
    if (!editRule) return null;
    return testPatternMatch(editRule.match_type, editRule.match_pattern, sampleInput);
  }, [editRule, sampleInput]);

  const catName = (id: string | null) => categories.find((c) => c.id === id)?.name ?? '—';

  const handleCreateRule = async (e: React.FormEvent) => {
    e.preventDefault();
    setCreatingRule(true);
    onError(null);
    try {
      await api.createRule({
        name: ruleForm.name,
        match_type: ruleForm.match_type,
        match_pattern: ruleForm.match_pattern,
        set_category_id: ruleForm.set_category_id || null,
        set_merchant: ruleForm.set_merchant || null,
        set_is_transfer: ruleForm.set_is_transfer ? true : null,
      });
      setRuleForm({
        name: '',
        match_type: 'contains',
        match_pattern: '',
        set_category_id: '',
        set_merchant: '',
        set_is_transfer: false,
      });
      onNotice('Rule created. Click "Run Rules on All Transactions" to run it retroactively.');
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed creating rule');
    } finally {
      setCreatingRule(false);
    }
  };

  const openEditRule = (r: CategorizationRule) => {
    onError(null);
    setSampleInput('');
    setEditRule({
      id: r.id,
      name: r.name,
      priority: r.priority,
      match_field:
        r.match_field === 'merchant' || r.match_field === 'description' ? r.match_field : 'any',
      match_type: r.match_type,
      match_pattern: r.match_pattern,
      set_category_id: r.set_category_id ?? '',
      set_merchant: r.set_merchant ?? '',
      set_is_transfer:
        r.set_is_transfer === 1
          ? 'transfer'
          : r.set_is_transfer === 0
            ? 'non_transfer'
            : 'unchanged',
      is_active: r.is_active === 1,
    });
  };

  const handleSaveEditRule = async (applyImmediately: boolean) => {
    if (!editRule) return;
    setSavingRule(true);
    onError(null);
    try {
      await api.updateRule(editRule.id, {
        name: editRule.name.trim(),
        priority: editRule.priority,
        match_field: editRule.match_field,
        match_type: editRule.match_type,
        match_pattern: editRule.match_pattern.trim(),
        set_category_id: editRule.set_category_id || null,
        set_merchant: editRule.set_merchant.trim() || null,
        set_is_transfer:
          editRule.set_is_transfer === 'transfer'
            ? true
            : editRule.set_is_transfer === 'non_transfer'
              ? false
              : null,
        is_active: editRule.is_active,
      });

      const savedName = editRule.name.trim();
      setEditRule(null);

      if (applyImmediately) {
        const res = await api.applyRules(false);
        onNotice(
          `Saved "${savedName}" and updated ${res.updated} transaction${res.updated === 1 ? '' : 's'}.`
        );
      } else {
        onNotice(
          `Saved "${savedName}". Click "Run Rules on All Transactions" when ready to apply retroactively.`
        );
      }
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed saving rule');
    } finally {
      setSavingRule(false);
    }
  };

  const handleToggleRuleActive = async (r: CategorizationRule) => {
    onError(null);
    try {
      await api.updateRule(r.id, { is_active: r.is_active === 0 });
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed toggling rule');
    }
  };

  const handleDeleteRule = async (id: string) => {
    onError(null);
    try {
      await api.deleteRule(id);
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed deleting rule');
    }
  };

  const handleApplyRules = async () => {
    setApplyingAll(true);
    onError(null);
    try {
      const res = await api.applyRules(false);
      onNotice(`Deterministic rules updated ${res.updated} transaction(s).`);
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed applying rules');
    } finally {
      setApplyingAll(false);
    }
  };

  const handleSuggestAi = async () => {
    setLoadingSuggestions(true);
    onError(null);
    try {
      const list = await api.suggestCategories();
      setSuggestions(list);
      if (list.length === 0) onNotice('No uncategorized merchants found!');
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed fetching AI suggestions');
    } finally {
      setLoadingSuggestions(false);
    }
  };

  const handleApproveSuggestion = async (s: CategorySuggestion) => {
    onError(null);
    try {
      const cat = categories.find(
        (c) => c.name.toLowerCase() === s.suggested_category.toLowerCase()
      );
      await api.createRule({
        name: `Auto: ${s.merchant}`,
        match_type: 'contains',
        match_pattern: s.suggested_pattern || s.merchant,
        set_category_id: cat?.id ?? null,
      });
      setSuggestions((prev) => prev.filter((item) => item.merchant !== s.merchant));
      await api.applyRules(true);
      await onReload();
      onNotice(`Created deterministic rule for ${s.merchant} -> ${s.suggested_category}`);
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed saving suggested rule');
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80">
        <form onSubmit={handleCreateRule} className="grid w-full gap-3 sm:grid-cols-6">
          <input
            type="text"
            required
            placeholder="Rule name"
            value={ruleForm.name}
            onChange={(e) => setRuleForm({ ...ruleForm, name: e.target.value })}
            className="rounded-xl border border-slate-300 bg-transparent px-3 py-2 text-xs dark:border-slate-700"
          />
          <select
            value={ruleForm.match_type}
            onChange={(e) => setRuleForm({ ...ruleForm, match_type: e.target.value })}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
          >
            <option value="contains">Contains</option>
            <option value="starts_with">Starts With</option>
            <option value="exact">Exact Match</option>
            <option value="regex">Regex</option>
          </select>
          <input
            type="text"
            required
            placeholder="Pattern (e.g. costco)"
            value={ruleForm.match_pattern}
            onChange={(e) => setRuleForm({ ...ruleForm, match_pattern: e.target.value })}
            className="rounded-xl border border-slate-300 bg-transparent px-3 py-2 font-mono text-xs dark:border-slate-700"
          />
          <select
            value={ruleForm.set_category_id}
            onChange={(e) => setRuleForm({ ...ruleForm, set_category_id: e.target.value })}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
          >
            <option value="">Assign Category...</option>
            {categories.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
          <label className="flex items-center gap-2 text-xs">
            <input
              type="checkbox"
              checked={ruleForm.set_is_transfer}
              onChange={(e) => setRuleForm({ ...ruleForm, set_is_transfer: e.target.checked })}
            />
            Mark Transfer
          </label>
          <button
            type="submit"
            disabled={creatingRule}
            className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-indigo-600 px-3 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            <Plus className="h-3.5 w-3.5" /> {creatingRule ? 'Adding...' : 'Add Rule'}
          </button>
        </form>
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          onClick={() => void handleApplyRules()}
          disabled={applyingAll}
          className="inline-flex items-center gap-2 rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
        >
          <Play className="h-3.5 w-3.5" />
          {applyingAll ? 'Running...' : 'Run Rules on All Transactions'}
        </button>
        {aiStatus?.enabled && (
          <button
            onClick={() => void handleSuggestAi()}
            disabled={loadingSuggestions}
            className="inline-flex items-center gap-2 rounded-xl border border-indigo-500/40 bg-indigo-500/10 px-4 py-2 text-xs font-semibold text-indigo-400 hover:bg-indigo-500/20 disabled:opacity-50"
          >
            <Sparkles className="h-3.5 w-3.5" />
            {loadingSuggestions ? 'Analyzing...' : 'AI: Suggest Rules for Uncategorized'}
          </button>
        )}
      </div>

      {suggestions.length > 0 && (
        <div className="space-y-2 rounded-2xl border border-indigo-500/30 bg-indigo-500/5 p-4">
          <div className="text-xs font-semibold text-indigo-400">
            AI Categorization Suggestions (approve to convert into deterministic rules)
          </div>
          {suggestions.map((s) => (
            <div
              key={s.merchant}
              className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs text-slate-800 dark:border-slate-800 dark:bg-slate-900/80 dark:text-slate-100"
            >
              <div>
                <strong>{s.merchant}</strong> →{' '}
                <span className="text-emerald-400">{s.suggested_category}</span>{' '}
                <span className="text-slate-500">({s.reasoning})</span>
              </div>
              <button
                onClick={() => void handleApproveSuggestion(s)}
                className="rounded-lg bg-indigo-600 px-2.5 py-1 text-[11px] font-semibold text-white"
              >
                Save as Rule
              </button>
            </div>
          ))}
        </div>
      )}

      <div className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-200 bg-slate-50 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/60">
              <tr>
                <th className="px-4 py-3">Priority</th>
                <th className="px-4 py-3">Rule</th>
                <th className="px-4 py-3">Match</th>
                <th className="px-4 py-3">Action</th>
                <th className="px-4 py-3 text-right">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-200 dark:divide-slate-800">
              {rules.map((r) => (
                <tr
                  key={r.id}
                  className={`transition hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
                    r.is_active === 0 ? 'opacity-55' : ''
                  }`}
                >
                  <td className="px-4 py-2.5 font-mono-num text-slate-500">{r.priority}</td>
                  <td className="px-4 py-2.5">
                    <button
                      type="button"
                      onClick={() => openEditRule(r)}
                      className="cursor-pointer text-left font-semibold hover:text-indigo-500 dark:hover:text-indigo-400"
                    >
                      {r.name}
                    </button>
                    {r.is_active === 0 && (
                      <span className="ml-2 rounded bg-slate-500/20 px-1.5 py-0.5 text-[10px] font-medium text-slate-400">
                        Paused
                      </span>
                    )}
                  </td>
                  <td className="px-4 py-2.5 font-mono text-[11px] text-slate-400">
                    <span className="rounded bg-slate-200 px-1.5 py-0.5 text-slate-700 dark:bg-slate-800 dark:text-slate-300">
                      {r.match_type}
                    </span>
                    {r.match_field !== 'any' && (
                      <span className="ml-1 rounded bg-slate-200/70 px-1.5 py-0.5 text-[10px] text-slate-600 dark:bg-slate-800/70 dark:text-slate-400">
                        {r.match_field}
                      </span>
                    )}{' '}
                    <span className="break-all">{r.match_pattern}</span>
                  </td>
                  <td className="px-4 py-2.5">
                    <span>{catName(r.set_category_id)}</span>
                    {r.set_merchant && (
                      <span className="ml-2 rounded bg-indigo-500/15 px-1.5 py-0.5 text-[10px] text-indigo-400">
                        → {r.set_merchant}
                      </span>
                    )}
                    {r.set_is_transfer === 1 && (
                      <span className="ml-2 rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] text-amber-400">
                        Transfer
                      </span>
                    )}
                  </td>
                  <td className="px-4 py-2.5 text-right whitespace-nowrap">
                    <div className="inline-flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => openEditRule(r)}
                        title="Edit rule"
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 hover:text-indigo-400 dark:hover:bg-slate-800"
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleToggleRuleActive(r)}
                        title={r.is_active === 1 ? 'Pause rule' : 'Enable rule'}
                        className={`rounded-lg p-1.5 hover:bg-slate-100 dark:hover:bg-slate-800 ${
                          r.is_active === 1
                            ? 'text-emerald-500 hover:text-amber-400'
                            : 'text-slate-500 hover:text-emerald-400'
                        }`}
                      >
                        <Power className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDeleteRule(r.id)}
                        title="Delete rule"
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {/* Edit Categorization Rule Modal */}
      <Modal
        open={!!editRule}
        onClose={() => setEditRule(null)}
        title="Edit Categorization Rule"
        subtitle="Lower priority numbers run first. Test your pattern against a sample merchant before saving."
        maxWidth="max-w-2xl"
      >
        {editRule && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void handleSaveEditRule(false);
            }}
            className="space-y-4"
          >
            <div className="grid gap-3 sm:grid-cols-3">
              <div className="sm:col-span-2">
                <label className="mb-1 block text-xs font-medium text-slate-400">Rule Name *</label>
                <input
                  type="text"
                  required
                  value={editRule.name}
                  onChange={(e) => setEditRule({ ...editRule, name: e.target.value })}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-400">Priority</label>
                <IntegerInput
                  value={editRule.priority}
                  min={0}
                  max={10000}
                  onChange={(priority) => setEditRule({ ...editRule, priority })}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 font-mono-num text-xs text-slate-100"
                />
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-400">Match Type</label>
                <select
                  value={editRule.match_type}
                  onChange={(e) =>
                    setEditRule({
                      ...editRule,
                      match_type: e.target.value as EditRuleForm['match_type'],
                    })
                  }
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
                >
                  <option value="contains">Contains (case-insensitive)</option>
                  <option value="starts_with">Starts With</option>
                  <option value="exact">Exact Match</option>
                  <option value="regex">Regex</option>
                </select>
              </div>
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-400">Match Field</label>
                <select
                  value={editRule.match_field}
                  onChange={(e) =>
                    setEditRule({
                      ...editRule,
                      match_field: e.target.value as EditRuleForm['match_field'],
                    })
                  }
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
                >
                  <option value="any">Merchant or Raw Description</option>
                  <option value="merchant">Merchant Only</option>
                  <option value="description">Raw Description Only</option>
                </select>
              </div>
            </div>

            <div>
              <label className="mb-1 block text-xs font-medium text-slate-400">
                Match Pattern *
              </label>
              <textarea
                rows={3}
                required
                value={editRule.match_pattern}
                onChange={(e) => setEditRule({ ...editRule, match_pattern: e.target.value })}
                className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 font-mono text-xs text-slate-100 outline-none focus:border-indigo-500"
              />
              {patternPreview && !patternPreview.valid && (
                <p className="mt-1 text-[11px] text-rose-400">{patternPreview.error}</p>
              )}
            </div>

            {/* Live Pattern Tester */}
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-950/70">
              <div className="mb-1.5 flex items-center justify-between gap-2">
                <label className="text-[11px] font-medium text-slate-400">
                  Test against a sample merchant / description
                </label>
                {sampleInput.trim() && patternPreview && patternPreview.valid && (
                  <span
                    className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                      patternPreview.matched
                        ? 'bg-emerald-500/15 text-emerald-400'
                        : 'bg-amber-500/15 text-amber-400'
                    }`}
                  >
                    {patternPreview.matched ? (
                      <>
                        <Check className="h-3 w-3" /> Matches!
                      </>
                    ) : (
                      <>
                        <X className="h-3 w-3" /> No match
                      </>
                    )}
                  </span>
                )}
              </div>
              <input
                type="text"
                placeholder="e.g. COSTCO GAS #2231 SPRINGFIELD TN"
                value={sampleInput}
                onChange={(e) => setSampleInput(e.target.value)}
                className="w-full rounded-lg border border-slate-800 bg-slate-900 px-2.5 py-1.5 font-mono text-xs text-slate-200 outline-none focus:border-indigo-500"
              />
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-400">
                  Assign Category
                </label>
                <select
                  value={editRule.set_category_id}
                  onChange={(e) => setEditRule({ ...editRule, set_category_id: e.target.value })}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
                >
                  <option value="">No category change</option>
                  {categories.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-400">
                  Rename Merchant (optional)
                </label>
                <input
                  type="text"
                  placeholder="Leave blank to keep original"
                  value={editRule.set_merchant}
                  onChange={(e) => setEditRule({ ...editRule, set_merchant: e.target.value })}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
                />
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <label className="mb-1 block text-xs font-medium text-slate-400">
                  Transfer Flag
                </label>
                <select
                  value={editRule.set_is_transfer}
                  onChange={(e) =>
                    setEditRule({
                      ...editRule,
                      set_is_transfer: e.target.value as EditRuleForm['set_is_transfer'],
                    })
                  }
                  className="rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
                >
                  <option value="unchanged">Leave unchanged</option>
                  <option value="transfer">Mark as Transfer (exclude from spending)</option>
                  <option value="non_transfer">Mark as Non-Transfer (normal cashflow)</option>
                </select>
              </div>

              <label className="mt-4 flex items-center gap-2 text-xs text-slate-300">
                <input
                  type="checkbox"
                  checked={editRule.is_active}
                  onChange={(e) => setEditRule({ ...editRule, is_active: e.target.checked })}
                />
                Rule Active
              </label>
            </div>

            <div className="flex flex-wrap justify-end gap-2 border-t border-slate-800 pt-3">
              <button
                type="button"
                onClick={() => setEditRule(null)}
                className="rounded-xl px-4 py-2 text-xs font-semibold text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-200"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={savingRule || (patternPreview !== null && !patternPreview.valid)}
                className="rounded-xl border border-indigo-500/40 bg-indigo-500/15 px-4 py-2 text-xs font-semibold text-indigo-300 hover:bg-indigo-500/25 disabled:opacity-50"
              >
                {savingRule ? 'Saving...' : 'Save Rule'}
              </button>
              <button
                type="button"
                disabled={savingRule || (patternPreview !== null && !patternPreview.valid)}
                onClick={() => void handleSaveEditRule(true)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
              >
                <Play className="h-3.5 w-3.5" />
                {savingRule ? 'Applying...' : 'Save & Apply to All Transactions'}
              </button>
            </div>
          </form>
        )}
      </Modal>
    </div>
  );
}
