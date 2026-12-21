import React, { useState } from 'react';
import { Trash2 } from 'lucide-react';
import { api } from '../../lib/api';
import type { ParserProfile } from '../../lib/types';

interface ParsersTabProps {
  profiles: ParserProfile[];
  onReload: () => Promise<void>;
  onNotice: (msg: string | null) => void;
  onError: (msg: string | null) => void;
}

export function ParsersTab({ profiles, onReload, onNotice, onError }: ParsersTabProps) {
  const [pdfForm, setPdfForm] = useState({
    name: '',
    format: 'pdf_statement' as 'pdf_statement' | 'pdf_bill' | 'pdf_paystub',
    institution: '',
    detect_pattern: '',
    date_regex: '',
    balance_regex: '',
    transaction_regex: '',
    invert_sign: false,
  });
  const [submitting, setSubmitting] = useState(false);

  const handleCreatePdfProfile = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitting(true);
    onError(null);
    try {
      await api.createParserProfile({
        name: pdfForm.name,
        format: pdfForm.format,
        institution: pdfForm.institution,
        config_json: {
          detect_pattern: pdfForm.detect_pattern,
          date_regex: pdfForm.date_regex || null,
          balance_regex: pdfForm.balance_regex || null,
          transaction_regex: pdfForm.transaction_regex || null,
          invert_sign: pdfForm.invert_sign,
        },
      });
      setPdfForm({
        name: '',
        format: 'pdf_statement',
        institution: '',
        detect_pattern: '',
        date_regex: '',
        balance_regex: '',
        transaction_regex: '',
        invert_sign: false,
      });
      onNotice('Saved custom deterministic PDF parser template.');
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed saving parser profile');
    } finally {
      setSubmitting(false);
    }
  };

  const handleDeleteProfile = async (id: string) => {
    onError(null);
    try {
      await api.deleteParserProfile(id);
      await onReload();
    } catch (err) {
      onError(err instanceof Error ? err.message : 'Failed deleting parser profile');
    }
  };

  return (
    <div className="space-y-6">
      <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80">
        <h2 className="mb-1 text-sm font-semibold">Add Custom Deterministic PDF Regex Template</h2>
        <p className="mb-4 text-xs text-slate-500">
          CSV profiles can be saved visually from the Inbox Column Mapper. Use this form to add
          custom regex rules for a specific bank, utility, or paystub PDF layout.
        </p>
        <form onSubmit={handleCreatePdfProfile} className="grid gap-3 sm:grid-cols-2">
          <input
            type="text"
            required
            placeholder="Template Name (e.g. Local Credit Union PDF)"
            value={pdfForm.name}
            onChange={(e) => setPdfForm({ ...pdfForm, name: e.target.value })}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
          <select
            value={pdfForm.format}
            onChange={(e) =>
              setPdfForm({
                ...pdfForm,
                format: e.target.value as 'pdf_statement' | 'pdf_bill' | 'pdf_paystub',
              })
            }
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          >
            <option value="pdf_statement">PDF Statement</option>
            <option value="pdf_bill">PDF Monthly Bill</option>
            <option value="pdf_paystub">PDF Paystub</option>
          </select>
          <input
            type="text"
            required
            placeholder="Detect regex (e.g. (?i)My Credit Union)"
            value={pdfForm.detect_pattern}
            onChange={(e) => setPdfForm({ ...pdfForm, detect_pattern: e.target.value })}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
          <input
            type="text"
            placeholder="Ending balance regex (group 1 = amount)"
            value={pdfForm.balance_regex}
            onChange={(e) => setPdfForm({ ...pdfForm, balance_regex: e.target.value })}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
          <input
            type="text"
            placeholder="Transaction line regex (groups: date, desc, amount)"
            value={pdfForm.transaction_regex}
            onChange={(e) => setPdfForm({ ...pdfForm, transaction_regex: e.target.value })}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100 sm:col-span-2"
          />
          <div className="flex items-center justify-between sm:col-span-2">
            <label className="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                checked={pdfForm.invert_sign}
                onChange={(e) => setPdfForm({ ...pdfForm, invert_sign: e.target.checked })}
              />
              Invert sign (positive charges → negative expenses)
            </label>
            <button
              type="submit"
              disabled={submitting}
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
            >
              {submitting ? 'Saving...' : 'Save Template'}
            </button>
          </div>
        </form>
      </div>

      <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80">
        <h2 className="mb-3 text-sm font-semibold">Saved Custom Profiles ({profiles.length})</h2>
        {profiles.length === 0 ? (
          <p className="text-xs text-slate-500">
            Built-in deterministic parsers (Chase, Amex, Capital One, BofA, Citi, Discover, Apple
            Card, OFX/QFX, and generic PDF layout parsers) are always active. Custom profiles you
            save will appear here.
          </p>
        ) : (
          <div className="space-y-2">
            {profiles.map((p) => (
              <div
                key={p.id}
                className="flex items-center justify-between rounded-xl border border-slate-800 px-3.5 py-2.5 text-xs"
              >
                <div>
                  <div className="font-semibold">{p.name}</div>
                  <div className="text-[11px] text-slate-500">
                    {p.format} • {p.institution || 'Custom'}
                  </div>
                </div>
                <button
                  onClick={() => void handleDeleteProfile(p.id)}
                  className="text-slate-400 hover:text-rose-400"
                >
                  <Trash2 className="h-4 w-4" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
