import { useEffect, useRef, useState } from 'react';

interface ScaledDecimalInputProps {
  value: number | null;
  onChange: (next: number | null) => void;
  scale?: number;
  decimals?: number;
  nullable?: boolean;
  placeholder?: string;
  className?: string;
  disabled?: boolean;
  'aria-label'?: string;
}

function formatScaled(value: number | null, scale: number, decimals: number): string {
  if (value === null) return '';
  return (value / scale).toFixed(decimals);
}

function parseScaled(raw: string, scale: number, nullable: boolean): number | null {
  const cleaned = raw.replace(/[$,\s]/g, '');
  if (cleaned === '' || cleaned === '-' || cleaned === '.' || cleaned === '-.') {
    return nullable ? null : 0;
  }
  const parsed = Number.parseFloat(cleaned);
  if (!Number.isFinite(parsed)) {
    return nullable ? null : 0;
  }
  return Math.round(parsed * scale);
}

/**
 * Controlled numeric input that stores integer-scaled values (e.g., cents with scale=100,
 * millipercent with scale=1000) without reformatting or jumping the cursor while typing.
 */
export function ScaledDecimalInput({
  value,
  onChange,
  scale = 100,
  decimals = 2,
  nullable = false,
  placeholder,
  className = '',
  disabled = false,
  'aria-label': ariaLabel,
}: ScaledDecimalInputProps) {
  const [focused, setFocused] = useState(false);
  const [draft, setDraft] = useState<string>(() => formatScaled(value, scale, decimals));
  const lastPropagatedRef = useRef<number | null>(value);

  useEffect(() => {
    if (!focused || value !== lastPropagatedRef.current) {
      setDraft(formatScaled(value, scale, decimals));
      lastPropagatedRef.current = value;
    }
  }, [value, scale, decimals, focused]);

  return (
    <input
      type="text"
      inputMode="decimal"
      disabled={disabled}
      aria-label={ariaLabel}
      placeholder={placeholder ?? (nullable ? '' : (0).toFixed(decimals))}
      value={draft}
      onFocus={() => {
        setFocused(true);
        if (!nullable && value === 0) {
          setDraft('');
        }
      }}
      onBlur={() => {
        setFocused(false);
        const parsed = parseScaled(draft, scale, nullable);
        lastPropagatedRef.current = parsed;
        if (parsed !== value) {
          onChange(parsed);
        }
        setDraft(formatScaled(parsed, scale, decimals));
      }}
      onChange={(e) => {
        const raw = e.target.value;
        setDraft(raw);
        const parsed = parseScaled(raw, scale, nullable);
        lastPropagatedRef.current = parsed;
        if (parsed !== value) {
          onChange(parsed);
        }
      }}
      className={className}
    />
  );
}

interface MoneyInputProps {
  valueCents: number;
  onChangeCents: (cents: number) => void;
  placeholder?: string;
  className?: string;
  disabled?: boolean;
  'aria-label'?: string;
}

export function MoneyInput({
  valueCents,
  onChangeCents,
  placeholder = '0.00',
  className,
  disabled,
  'aria-label': ariaLabel,
}: MoneyInputProps) {
  return (
    <ScaledDecimalInput
      value={valueCents}
      onChange={(v) => onChangeCents(v ?? 0)}
      scale={100}
      decimals={2}
      nullable={false}
      placeholder={placeholder}
      className={className}
      disabled={disabled}
      aria-label={ariaLabel}
    />
  );
}

interface NullableMoneyInputProps {
  valueCents: number | null;
  onChangeCents: (cents: number | null) => void;
  placeholder?: string;
  className?: string;
  disabled?: boolean;
  'aria-label'?: string;
}

export function NullableMoneyInput({
  valueCents,
  onChangeCents,
  placeholder = 'Optional',
  className,
  disabled,
  'aria-label': ariaLabel,
}: NullableMoneyInputProps) {
  return (
    <ScaledDecimalInput
      value={valueCents}
      onChange={onChangeCents}
      scale={100}
      decimals={2}
      nullable={true}
      placeholder={placeholder}
      className={className}
      disabled={disabled}
      aria-label={ariaLabel}
    />
  );
}

interface IntegerInputProps {
  value: number;
  onChange: (next: number) => void;
  min?: number;
  max?: number;
  placeholder?: string;
  className?: string;
  disabled?: boolean;
  'aria-label'?: string;
}

/**
 * Controlled integer input (e.g. Tax Year) that allows clearing/editing freely
 * without snapping back to a fallback value mid-keystroke.
 */
export function IntegerInput({
  value,
  onChange,
  min = 0,
  max = 999999,
  placeholder,
  className = '',
  disabled = false,
  'aria-label': ariaLabel,
}: IntegerInputProps) {
  const [focused, setFocused] = useState(false);
  const [draft, setDraft] = useState<string>(() => String(value));
  const lastPropagatedRef = useRef<number>(value);

  useEffect(() => {
    if (!focused || value !== lastPropagatedRef.current) {
      setDraft(String(value));
      lastPropagatedRef.current = value;
    }
  }, [value, focused]);

  return (
    <input
      type="text"
      inputMode="numeric"
      disabled={disabled}
      aria-label={ariaLabel}
      placeholder={placeholder}
      value={draft}
      onFocus={() => setFocused(true)}
      onBlur={() => {
        setFocused(false);
        const parsed = Number.parseInt(draft.replace(/[^0-9-]/g, ''), 10);
        if (Number.isFinite(parsed) && parsed >= min && parsed <= max) {
          lastPropagatedRef.current = parsed;
          if (parsed !== value) onChange(parsed);
          setDraft(String(parsed));
        } else {
          setDraft(String(value));
        }
      }}
      onChange={(e) => {
        const raw = e.target.value;
        setDraft(raw);
        const cleaned = raw.replace(/[^0-9-]/g, '');
        if (cleaned !== '' && cleaned !== '-') {
          const parsed = Number.parseInt(cleaned, 10);
          if (Number.isFinite(parsed) && parsed >= min && parsed <= max) {
            lastPropagatedRef.current = parsed;
            if (parsed !== value) onChange(parsed);
          }
        }
      }}
      className={className}
    />
  );
}
