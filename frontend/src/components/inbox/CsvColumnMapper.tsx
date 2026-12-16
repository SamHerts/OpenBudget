import { useEffect, useState } from 'react';
import { RefreshCw } from 'lucide-react';
import type { CsvMappingConfig } from '../../lib/types';

interface CsvColumnMapperProps {
  headers: string[];
  onApply: (config: CsvMappingConfig, saveProfileName?: string) => Promise<void>;
}

export function CsvColumnMapper({ headers, onApply }: CsvColumnMapperProps) {
  const [dateCol, setDateCol] = useState(headers[0] ?? '');
  const [descCol, setDescCol] = useState(headers[1] ?? '');
  const [amtCol, setAmtCol] = useState(headers[2] ?? '');
  const [debitCol, setDebitCol] = useState('');
  const [creditCol, setCreditCol] = useState('');
  const [balCol, setBalCol] = useState('');
  const [invert, setInvert] = useState(false);
  const [profileName, setProfileName] = useState('');
  const [applying, setApplying] = useState(false);

  useEffect(() => {
    setDateCol(headers[0] ?? '');
    setDescCol(headers[1] ?? '');
    setAmtCol(headers[2] ?? '');
    setDebitCol('');
    setCreditCol('');
    setBalCol('');
  }, [headers]);

  const handleApply = async () => {
    setApplying(true);
    try {
      await onApply(
        {
          date_column: dateCol,
          description_column: descCol,
          amount_column: amtCol || null,
          debit_column: debitCol || null,
          credit_column: creditCol || null,
          balance_column: balCol || null,
          invert_sign: invert,
          skip_rows: 0,
        },
        profileName.trim() || undefined
      );
    } finally {
      setApplying(false);
    }
  };

  return (
    <div className="mb-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-950">
      <div className="mb-3 text-xs font-semibold">
        Deterministic CSV Column Mapper (save once, auto-applied forever)
      </div>
      <div className="grid gap-3 sm:grid-cols-3 lg:grid-cols-6">
        {[
          { label: 'Date *', val: dateCol, set: setDateCol },
          { label: 'Description *', val: descCol, set: setDescCol },
          { label: 'Amount', val: amtCol, set: setAmtCol },
          { label: 'Debit (optional)', val: debitCol, set: setDebitCol },
          { label: 'Credit (optional)', val: creditCol, set: setCreditCol },
          { label: 'Running Balance', val: balCol, set: setBalCol },
        ].map((f) => (
          <div key={f.label}>
            <label className="mb-1 block text-[11px] text-slate-500">{f.label}</label>
            <select
              value={f.val}
              onChange={(e) => f.set(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
            >
              <option value="">— None —</option>
              {headers.map((h) => (
                <option key={h} value={h}>
                  {h}
                </option>
              ))}
            </select>
          </div>
        ))}
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-4">
        <label className="flex items-center gap-2 text-xs">
          <input
            type="checkbox"
            checked={invert}
            onChange={(e) => setInvert(e.target.checked)}
          />
          Invert sign (positive = spending, e.g. Amex / Apple Card)
        </label>
        <input
          type="text"
          placeholder="Save profile as (e.g., My Credit Union)"
          value={profileName}
          onChange={(e) => setProfileName(e.target.value)}
          className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
        />
        <button
          type="button"
          disabled={applying}
          onClick={() => void handleApply()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${applying ? 'animate-spin' : ''}`} />
          {applying ? 'Applying...' : 'Apply Mapping'}
        </button>
      </div>
    </div>
  );
}
