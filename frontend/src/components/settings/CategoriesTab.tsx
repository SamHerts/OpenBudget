import React, { useEffect, useMemo, useState } from 'react';
import { Lock, Trash2 } from 'lucide-react';
import { api } from '../../lib/api';
import type { Category } from '../../lib/types';

const KIND_ORDER: Category['kind'][] = ['expense', 'income', 'savings', 'transfer'];

const KIND_LABEL: Record<Category['kind'], { title: string; hint: string }> = {
  expense: { title: 'Expense', hint: 'Counted as spending; can have a monthly budget' },
  income: { title: 'Income', hint: 'Counted as income' },
  savings: { title: 'Savings', hint: 'Money set aside; counts toward Saved & Invested' },
  transfer: { title: 'Transfer', hint: 'Movement between your own accounts; ignored in cash flow' },
};

function CategoryRow({
  category,
  onSave,
  onDelete,
}: {
  category: Category;
  onSave: (id: string, patch: { name?: string; color?: string; kind?: string }) => Promise<void>;
  onDelete: (c: Category) => Promise<void>;
}) {
  const [name, setName] = useState(category.name);
  const [color, setColor] = useState(category.color);

  useEffect(() => {
    setName(category.name);
    setColor(category.color);
  }, [category.name, category.color]);

  const isSystem = category.is_system === 1;

  const commitName = () => {
    const trimmed = name.trim();
    if (!trimmed) {
      setName(category.name);
      return;
    }
    if (trimmed !== category.name) void onSave(category.id, { name: trimmed });
  };

  return (
    <div className="flex items-center gap-2.5 rounded-xl px-2 py-1.5 hover:bg-slate-50 dark:hover:bg-slate-800/40">
      <input
        type="color"
        value={color}
        onChange={(e) => setColor(e.target.value)}
        onBlur={() => {
          if (color !== category.color) void onSave(category.id, { color });
        }}
        aria-label={`Color for ${category.name}`}
        className="h-6 w-6 shrink-0 cursor-pointer rounded-md border-0 bg-transparent p-0"
      />
      <input
        type="text"
        value={name}
        disabled={isSystem}
        onChange={(e) => setName(e.target.value)}
        onBlur={commitName}
        onKeyDown={(e) => {
          if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
          if (e.key === 'Escape') {
            setName(category.name);
            (e.target as HTMLInputElement).blur();
          }
        }}
        aria-label="Category name"
        className="min-w-0 flex-1 rounded-lg border border-transparent bg-transparent px-2 py-1 text-xs font-medium hover:border-slate-200 focus:border-indigo-500 focus:outline-none disabled:hover:border-transparent dark:hover:border-slate-700"
      />
      {isSystem ? (
        <span
          title="Built-in category: it can be recolored but not renamed, re-typed or deleted"
          className="inline-flex items-center gap-1 text-[10px] text-slate-400"
        >
          <Lock className="h-3 w-3" />
          Built-in
        </span>
      ) : (
        <>
          <select
            value={category.kind}
            onChange={(e) => void onSave(category.id, { kind: e.target.value })}
            aria-label={`Type for ${category.name}`}
            className="rounded-lg border border-slate-200 bg-white px-1.5 py-1 text-[11px] dark:border-slate-700 dark:bg-slate-950"
          >
            {KIND_ORDER.map((k) => (
              <option key={k} value={k}>
                {KIND_LABEL[k].title}
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={() => void onDelete(category)}
            title={`Delete "${category.name}"`}
            className="rounded-lg p-1 text-slate-400 hover:bg-rose-500/10 hover:text-rose-400"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </>
      )}
    </div>
  );
}

interface CategoriesTabProps {
  categories: Category[];
  onReload: () => Promise<void>;
  onNotice: (msg: string | null) => void;
  onError: (msg: string | null) => void;
}

export function CategoriesTab({ categories, onReload, onNotice, onError }: CategoriesTabProps) {
  const [form, setForm] = useState({ name: '', kind: 'expense', color: '#6366f1' });
  const [submitting, setSubmitting] = useState(false);

  const grouped = useMemo(
    () =>
      KIND_ORDER.map((kind) => ({
        kind,
        items: categories.filter((c) => c.kind === kind),
      })).filter((g) => g.items.length > 0),
    [categories]
  );

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitting(true);
    onError(null);
    try {
      await api.createCategory({ name: form.name.trim(), kind: form.kind, color: form.color });
      onNotice(
        `Category "${form.name.trim()}" created.${form.kind === 'expense' ? ' Set its budget on the Budgets page.' : ''}`
      );
      setForm({ name: '', kind: form.kind, color: '#6366f1' });
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed creating category');
    } finally {
      setSubmitting(false);
    }
  };

  const handleSave = async (id: string, patch: { name?: string; color?: string; kind?: string }) => {
    onError(null);
    try {
      await api.updateCategory(id, patch);
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed updating category');
    }
  };

  const handleDelete = async (c: Category) => {
    if (
      !window.confirm(
        `Delete "${c.name}"? Its transactions become uncategorized, and rules that assign it stop setting a category.`
      )
    ) {
      return;
    }
    onError(null);
    try {
      await api.deleteCategory(c.id);
      onNotice(`Category "${c.name}" deleted.`);
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed deleting category');
    }
  };

  return (
    <div className="space-y-6">
      <form
        onSubmit={handleCreate}
        className="flex flex-wrap items-center gap-2 rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80"
      >
        <input
          type="color"
          value={form.color}
          onChange={(e) => setForm({ ...form, color: e.target.value })}
          aria-label="New category color"
          className="h-9 w-9 cursor-pointer rounded-xl border border-slate-300 bg-transparent p-1 dark:border-slate-700"
        />
        <input
          type="text"
          required
          placeholder="New category name"
          value={form.name}
          onChange={(e) => setForm({ ...form, name: e.target.value })}
          className="min-w-48 flex-1 rounded-xl border border-slate-300 bg-transparent px-3 py-2 text-xs dark:border-slate-700"
        />
        <select
          value={form.kind}
          onChange={(e) => setForm({ ...form, kind: e.target.value })}
          aria-label="New category type"
          className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
        >
          {KIND_ORDER.map((k) => (
            <option key={k} value={k}>
              {KIND_LABEL[k].title}
            </option>
          ))}
        </select>
        <button
          type="submit"
          disabled={submitting || !form.name.trim()}
          className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
        >
          {submitting ? 'Adding…' : 'Add Category'}
        </button>
      </form>

      <div className="grid gap-4 lg:grid-cols-2">
        {grouped.map((g) => (
          <div
            key={g.kind}
            className="rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/80"
          >
            <div className="mb-2 px-2">
              <h2 className="text-sm font-semibold">
                {KIND_LABEL[g.kind].title}{' '}
                <span className="font-normal text-slate-400">({g.items.length})</span>
              </h2>
              <p className="text-[11px] text-slate-500">{KIND_LABEL[g.kind].hint}</p>
            </div>
            <div className="space-y-0.5">
              {g.items.map((c) => (
                <CategoryRow key={c.id} category={c} onSave={handleSave} onDelete={handleDelete} />
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
