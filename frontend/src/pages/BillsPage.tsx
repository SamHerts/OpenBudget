import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowUpDown,
  BarChart3,
  CalendarClock,
  CheckCircle2,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Clock,
  Layers,
  Plus,
  Repeat,
  Search,
  Sparkles,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import {
  currentMonthKey,
  formatMoney,
  formatMonthLabel,
  shiftMonthKey,
} from '../lib/format';
import type {
  Account,
  BillFrequency,
  BillsFilterStatus,
  BillStatusItem,
  BillsViewIntent,
  Category,
  DiscoveredBillCandidate,
  TransactionsFilterIntent,
} from '../lib/types';
import { KpiCard } from '../components/KpiCard';
import { BillsBreakdownChart } from '../components/charts/SpendingCharts';
import { BillDiscoveryPanel } from '../components/bills/BillDiscoveryPanel';
import { BillFormModal } from '../components/bills/BillFormModal';
import { BillRow } from '../components/bills/BillRow';
import {
  billFormToPayload,
  billToFormState,
  buildCandidateDraft,
  EMPTY_BILL_FORM,
  formatIsoDate,
  FREQUENCY_META,
  FREQUENCY_ORDER,
  normalizeFrequency,
  statusUrgencyRank,
  type BillFormState,
  type CandidateDraft,
} from '../components/bills/types';

type GroupByMode = 'cadence' | 'category' | 'status' | 'none';
type SortByMode = 'due_date' | 'urgency' | 'amount_desc' | 'monthly_eq_desc' | 'name';

interface BillGroup {
  key: string;
  title: string;
  subtitle?: string;
  dotClass: string;
  items: BillStatusItem[];
  dueNetCents: number;
  monthlyEqCents: number;
  dueCount: number;
}

interface BillsPageProps {
  viewIntent?: BillsViewIntent | null;
  intentVersion?: number;
  onMonthChanged?: (month: string) => void;
  onOpenTransactions?: (intent: TransactionsFilterIntent) => void;
}

export function BillsPage({
  viewIntent,
  intentVersion = 0,
  onMonthChanged,
  onOpenTransactions,
}: BillsPageProps) {
  const [month, setMonth] = useState(() => viewIntent?.month || currentMonthKey());
  const [statusFilter, setStatusFilter] = useState<BillsFilterStatus>(
    () => viewIntent?.filter ?? 'all'
  );
  const [frequencyFilter, setFrequencyFilter] = useState<BillFrequency | 'all'>('all');
  const [groupBy, setGroupBy] = useState<GroupByMode>('cadence');
  const [sortBy, setSortBy] = useState<SortByMode>('due_date');
  const [search, setSearch] = useState('');
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [showChart, setShowChart] = useState<boolean>(() => viewIntent?.showChart ?? false);

  useEffect(() => {
    if (viewIntent?.month) setMonth(viewIntent.month);
    if (viewIntent?.filter !== undefined) setStatusFilter(viewIntent.filter);
    if (viewIntent?.showChart !== undefined) setShowChart(viewIntent.showChart);
  }, [intentVersion, viewIntent]);

  useEffect(() => {
    onMonthChanged?.(month);
  }, [month, onMonthChanged]);

  const [bills, setBills] = useState<BillStatusItem[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [error, setError] = useState<string | null>(null);

  // Create / Edit modal state
  const [modalOpen, setModalOpen] = useState(false);
  const [editingBillId, setEditingBillId] = useState<string | null>(null);
  const [form, setForm] = useState<BillFormState>(EMPTY_BILL_FORM);
  const [savingBill, setSavingBill] = useState(false);
  const [modalError, setModalError] = useState<string | null>(null);

  // Auto-discovery state
  const [candidates, setCandidates] = useState<DiscoveredBillCandidate[]>([]);
  const [drafts, setDrafts] = useState<Record<string, CandidateDraft>>({});
  const [dismissedCount, setDismissedCount] = useState(0);
  const [discoverOpen, setDiscoverOpen] = useState(true);
  const [scanning, setScanning] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [busyBillId, setBusyBillId] = useState<string | null>(null);
  const [bulkApproving, setBulkApproving] = useState(false);
  const [scanNotice, setScanNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [b, c, a] = await Promise.all([
        api.listBills(month),
        api.listCategories(),
        api.listAccounts(),
      ]);
      setBills(b);
      setCategories(c);
      setAccounts(a);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed loading bills');
    }
  }, [month]);

  const runDiscovery = useCallback(async (showEmptyNotice = false) => {
    setScanning(true);
    setScanNotice(null);
    try {
      const res = await api.discoverBills();
      setCandidates(res.candidates);
      setDismissedCount(res.dismissed_count);
      setDrafts((prev) => {
        const next: Record<string, CandidateDraft> = {};
        for (const cand of res.candidates) {
          next[cand.fingerprint] = prev[cand.fingerprint] ?? buildCandidateDraft(cand);
        }
        return next;
      });
      if (res.candidates.length > 0) {
        setDiscoverOpen(true);
      } else if (showEmptyNotice) {
        setDiscoverOpen(true);
        setScanNotice('No new untracked recurring bills were found in your ledger.');
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Bill auto-discovery failed');
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    void runDiscovery(false);
  }, [runDiscovery]);

  // ── Summary metrics (distinguish cash due this month vs normalized monthly run-rate) ──
  const dueBills = useMemo(() => bills.filter((b) => b.is_due_in_period), [bills]);
  const offCycleBills = useMemo(() => bills.filter((b) => !b.is_due_in_period), [bills]);

  const dueGross = dueBills.reduce((acc, b) => acc + b.actual_amount_cents, 0);
  const dueOffsets = dueBills.reduce((acc, b) => acc + b.offset_amount_cents, 0);
  const dueNet = dueBills.reduce((acc, b) => acc + b.net_amount_cents, 0);
  const paidDueBills = dueBills.filter((b) => b.status === 'paid');
  const paidNet = paidDueBills.reduce((acc, b) => acc + b.net_amount_cents, 0);
  const monthlyRunRate = bills.reduce((acc, b) => acc + b.monthly_equivalent_cents, 0);
  const annualizedTotal = monthlyRunRate * 12;

  const overdueCount = bills.filter((b) => b.status === 'overdue').length;
  const awaitingBills = useMemo(() => bills.filter((b) => b.status === 'awaiting'), [bills]);
  const upcomingCount = bills.filter((b) => b.status === 'upcoming').length;
  const paidCount = paidDueBills.length;
  const anomalyCount = bills.filter((b) => b.is_anomaly).length;
  const mismatchCount = bills.filter((b) => b.due_day_mismatch).length;
  const attentionCount = overdueCount + anomalyCount + mismatchCount;

  const latestDataThrough = useMemo(() => {
    const dates = awaitingBills
      .map((b) => b.data_through)
      .filter((d): d is string => Boolean(d))
      .sort();
    return dates.length > 0 ? dates[dates.length - 1] : null;
  }, [awaitingBills]);

  const frequencyCounts = useMemo(() => {
    const map: Partial<Record<BillFrequency, number>> = {};
    for (const item of bills) {
      const f = normalizeFrequency(item.bill.frequency);
      map[f] = (map[f] ?? 0) + 1;
    }
    return map;
  }, [bills]);

  const activeFrequencies = useMemo(
    () => FREQUENCY_ORDER.filter((f) => (frequencyCounts[f] ?? 0) > 0),
    [frequencyCounts]
  );

  // ── Filter + Sort + Group ──
  const visibleBills = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = bills.filter((item) => {
      if (frequencyFilter !== 'all' && normalizeFrequency(item.bill.frequency) !== frequencyFilter) {
        return false;
      }
      if (statusFilter === 'due' && !item.is_due_in_period) return false;
      if (statusFilter === 'anomalies' && !item.is_anomaly) return false;
      if (
        statusFilter !== 'all' &&
        statusFilter !== 'due' &&
        statusFilter !== 'anomalies' &&
        item.status !== statusFilter
      ) {
        return false;
      }
      if (q) {
        const hay = [
          item.bill.name,
          item.bill.vendor_pattern,
          item.category_name ?? '',
          item.account_name ?? '',
          item.bill.frequency,
        ]
          .join(' ')
          .toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });

    const sorted = filtered.slice();
    sorted.sort((a, b) => {
      switch (sortBy) {
        case 'urgency':
          return (
            statusUrgencyRank(a) - statusUrgencyRank(b) ||
            a.due_date.localeCompare(b.due_date) ||
            a.bill.name.localeCompare(b.bill.name)
          );
        case 'amount_desc':
          return b.net_amount_cents - a.net_amount_cents || a.bill.name.localeCompare(b.bill.name);
        case 'monthly_eq_desc':
          return (
            b.monthly_equivalent_cents - a.monthly_equivalent_cents ||
            a.bill.name.localeCompare(b.bill.name)
          );
        case 'name':
          return a.bill.name.localeCompare(b.bill.name);
        case 'due_date':
        default:
          return (
            Number(b.is_due_in_period) - Number(a.is_due_in_period) ||
            a.due_date.localeCompare(b.due_date) ||
            a.bill.name.localeCompare(b.bill.name)
          );
      }
    });
    return sorted;
  }, [bills, frequencyFilter, search, sortBy, statusFilter]);

  const groups: BillGroup[] = useMemo(() => {
    const buildGroup = (
      key: string,
      title: string,
      dotClass: string,
      items: BillStatusItem[],
      subtitle?: string
    ): BillGroup => {
      const dueInGroup = items.filter((i) => i.is_due_in_period);
      return {
        key,
        title,
        subtitle,
        dotClass,
        items,
        dueNetCents: dueInGroup.reduce((s, i) => s + i.net_amount_cents, 0),
        monthlyEqCents: items.reduce((s, i) => s + i.monthly_equivalent_cents, 0),
        dueCount: dueInGroup.length,
      };
    };

    if (groupBy === 'none') {
      return [
        buildGroup('all', 'All Recurring Bills', 'bg-indigo-500', visibleBills),
      ];
    }

    if (groupBy === 'cadence') {
      return FREQUENCY_ORDER.map((freq) => {
        const meta = FREQUENCY_META[freq];
        const items = visibleBills.filter((i) => normalizeFrequency(i.bill.frequency) === freq);
        return buildGroup(freq, meta.pluralLabel, meta.dotClass, items);
      }).filter((g) => g.items.length > 0);
    }

    if (groupBy === 'category') {
      const map = new Map<string, BillStatusItem[]>();
      for (const item of visibleBills) {
        const cat = item.category_name || 'Uncategorized';
        const list = map.get(cat) ?? [];
        list.push(item);
        map.set(cat, list);
      }
      return Array.from(map.entries())
        .map(([cat, items]) => buildGroup(`cat:${cat}`, cat, 'bg-indigo-500', items))
        .sort((a, b) => b.monthlyEqCents - a.monthlyEqCents || a.title.localeCompare(b.title));
    }

    // groupBy === 'status'
    const buckets: { key: string; title: string; subtitle: string; dot: string; match: (b: BillStatusItem) => boolean }[] = [
      {
        key: 'st:overdue',
        title: 'Past Due / Overdue',
        subtitle: 'Unpaid past due date in imported statements',
        dot: 'bg-rose-500',
        match: (b) => b.status === 'overdue',
      },
      {
        key: 'st:awaiting',
        title: 'Awaiting Statement',
        subtitle: 'Due date passed, newer statements not yet imported',
        dot: 'bg-amber-500',
        match: (b) => b.status === 'awaiting',
      },
      {
        key: 'st:upcoming',
        title: 'Upcoming This Month',
        subtitle: 'Scheduled later this month',
        dot: 'bg-sky-500',
        match: (b) => b.status === 'upcoming',
      },
      {
        key: 'st:paid',
        title: 'Paid This Month',
        subtitle: 'Matched transaction or confirmed paid',
        dot: 'bg-emerald-500',
        match: (b) => b.status === 'paid',
      },
      {
        key: 'st:not_due',
        title: 'Not Due This Month (Off-Cycle)',
        subtitle: 'Quarterly, semi-annual & annual bills scheduled in other months',
        dot: 'bg-slate-400',
        match: (b) => b.status === 'not_due',
      },
    ];
    return buckets
      .map((b) => buildGroup(b.key, b.title, b.dot, visibleBills.filter(b.match), b.subtitle))
      .filter((g) => g.items.length > 0);
  }, [groupBy, visibleBills]);

  const selectedCandidates = candidates.filter((c) => drafts[c.fingerprint]?.selected);
  const isCurrentMonth = month === currentMonthKey();

  const updateDraft = (fp: string, patch: Partial<CandidateDraft>) => {
    setDrafts((prev) => {
      const cur = prev[fp];
      if (!cur) return prev;
      return { ...prev, [fp]: { ...cur, ...patch } };
    });
  };

  const openAddModal = () => {
    setEditingBillId(null);
    setForm(EMPTY_BILL_FORM);
    setModalError(null);
    setModalOpen(true);
  };

  const openEditModal = (item: BillStatusItem) => {
    setEditingBillId(item.bill.id);
    setForm(billToFormState(item.bill, item.effective_anchor_date));
    setModalError(null);
    setModalOpen(true);
  };

  const handleSaveBill = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingBill(true);
    setModalError(null);
    try {
      const payload = billFormToPayload(form);
      if (editingBillId) {
        await api.updateBill(editingBillId, payload);
      } else {
        await api.createBill(payload);
      }
      setModalOpen(false);
      setEditingBillId(null);
      setForm(EMPTY_BILL_FORM);
      await Promise.all([load(), runDiscovery(false)]);
    } catch (err) {
      setModalError(err instanceof Error ? err.message : 'Failed saving bill');
    } finally {
      setSavingBill(false);
    }
  };

  const handleApproveCandidate = async (cand: DiscoveredBillCandidate) => {
    const d = drafts[cand.fingerprint] ?? buildCandidateDraft(cand);
    setBusyKey(cand.fingerprint);
    setError(null);
    try {
      await api.createBill(
        billFormToPayload(d, { name: cand.suggested_name, vendor_pattern: cand.vendor_pattern })
      );
      setCandidates((prev) => prev.filter((c) => c.fingerprint !== cand.fingerprint));
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed approving bill');
    } finally {
      setBusyKey(null);
    }
  };

  const handleApproveSelected = async () => {
    if (selectedCandidates.length === 0) return;
    setBulkApproving(true);
    setError(null);
    try {
      const payload = selectedCandidates.map((cand) => {
        const d = drafts[cand.fingerprint] ?? buildCandidateDraft(cand);
        return billFormToPayload(d, {
          name: cand.suggested_name,
          vendor_pattern: cand.vendor_pattern,
        });
      });
      await api.bulkCreateBills(payload);
      await Promise.all([load(), runDiscovery(false)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed approving selected bills');
    } finally {
      setBulkApproving(false);
    }
  };

  const handleDismissCandidate = async (cand: DiscoveredBillCandidate) => {
    setBusyKey(cand.fingerprint);
    setError(null);
    try {
      const res = await api.dismissBillCandidate(cand.fingerprint);
      setDismissedCount(res.dismissed_count);
      setCandidates((prev) => prev.filter((c) => c.fingerprint !== cand.fingerprint));
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed dismissing bill candidate');
    } finally {
      setBusyKey(null);
    }
  };

  const handleResetDismissed = async () => {
    setError(null);
    try {
      await api.resetDismissedBillCandidates();
      await runDiscovery(true);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed restoring dismissed candidates');
    }
  };

  const handleMarkPaid = async (item: BillStatusItem) => {
    setBusyBillId(item.bill.id);
    setError(null);
    try {
      await api.markBillPaid(item.bill.id, {
        billing_month: month,
        due_date: item.due_date,
        amount_cents: item.actual_amount_cents,
      });
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed marking bill paid');
    } finally {
      setBusyBillId(null);
    }
  };

  const handleUnmarkPaid = async (item: BillStatusItem) => {
    setBusyBillId(item.bill.id);
    setError(null);
    try {
      await api.unmarkBillPaid(item.bill.id, month);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed undoing manual payment');
    } finally {
      setBusyBillId(null);
    }
  };

  const handleSyncDueDay = async (item: BillStatusItem, typicalDay: number) => {
    setBusyBillId(item.bill.id);
    setError(null);
    try {
      const anchor = item.bill.anchor_date ?? item.effective_anchor_date;
      let nextAnchor: string | undefined;
      if (anchor && normalizeFrequency(item.bill.frequency) !== 'monthly') {
        const [yStr, mStr] = anchor.split('-');
        const y = Number(yStr);
        const m = Number(mStr);
        if (y && m) {
          const maxD = new Date(y, m, 0).getDate();
          nextAnchor = `${yStr}-${mStr}-${String(Math.min(typicalDay, maxD)).padStart(2, '0')}`;
        }
      }
      await api.updateBill(item.bill.id, {
        due_day: typicalDay,
        ...(nextAnchor ? { anchor_date: nextAnchor } : {}),
      });
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed syncing bill due day');
    } finally {
      setBusyBillId(null);
    }
  };

  const handleDelete = async (id: string) => {
    setBusyBillId(id);
    setError(null);
    try {
      await api.deleteBill(id);
      await Promise.all([load(), runDiscovery(false)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed deleting bill');
    } finally {
      setBusyBillId(null);
    }
  };

  const toggleGroup = (key: string) => {
    setCollapsedGroups((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const statusChips: { key: BillsFilterStatus; label: string; count: number }[] = [
    { key: 'all', label: 'All', count: bills.length },
    { key: 'due', label: 'Due This Month', count: dueBills.length },
    { key: 'paid', label: 'Paid', count: paidCount },
    { key: 'upcoming', label: 'Upcoming', count: upcomingCount },
    ...(awaitingBills.length > 0
      ? [{ key: 'awaiting' as BillsFilterStatus, label: 'Awaiting', count: awaitingBills.length }]
      : []),
    { key: 'overdue', label: 'Overdue', count: overdueCount },
    ...(offCycleBills.length > 0
      ? [{ key: 'not_due' as BillsFilterStatus, label: 'Off-Cycle', count: offCycleBills.length }]
      : []),
    ...(anomalyCount > 0
      ? [{ key: 'anomalies' as BillsFilterStatus, label: 'Price Drift', count: anomalyCount }]
      : []),
  ];

  const alertSubtext = (() => {
    const parts: string[] = [];
    if (overdueCount > 0) parts.push(`${overdueCount} overdue`);
    if (anomalyCount > 0) parts.push(`${anomalyCount} price drift`);
    if (mismatchCount > 0) parts.push(`${mismatchCount} due-day mismatch`);
    return parts.length > 0 ? parts.join(' • ') : 'All schedules & amounts look healthy';
  })();

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Recurring Bills &amp; Subscriptions</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Track weekly, monthly, quarterly, semi-annual, and annual bills with real due dates,
            cycle status, and card credits
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center rounded-xl border border-slate-200 bg-white p-1 dark:border-slate-800 dark:bg-slate-900">
            <button
              type="button"
              onClick={() => setMonth((m) => shiftMonthKey(m, -1))}
              title="Previous month"
              className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <span className="min-w-36 px-3 text-center text-xs font-semibold">
              {formatMonthLabel(month)}
            </span>
            <button
              type="button"
              onClick={() => setMonth((m) => shiftMonthKey(m, 1))}
              title="Next month"
              className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
            {!isCurrentMonth && (
              <button
                type="button"
                onClick={() => setMonth(currentMonthKey())}
                className="ml-1 rounded-lg bg-indigo-500/10 px-2 py-1 text-[11px] font-semibold text-indigo-500 hover:bg-indigo-500/20 dark:text-indigo-400"
              >
                Today
              </button>
            )}
          </div>
          <button
            type="button"
            onClick={() => {
              if (!discoverOpen) setDiscoverOpen(true);
              void runDiscovery(true);
            }}
            disabled={scanning}
            className="inline-flex items-center gap-2 rounded-xl border border-indigo-500/40 bg-indigo-500/10 px-3.5 py-2 text-xs font-semibold text-indigo-500 hover:bg-indigo-500/20 disabled:opacity-50 dark:text-indigo-400"
          >
            <Sparkles className={`h-4 w-4 ${scanning ? 'animate-spin' : ''}`} />
            {scanning ? 'Scanning...' : 'Auto-Find Bills'}
            {candidates.length > 0 && (
              <span className="rounded-full bg-indigo-500 px-1.5 py-0.5 text-[10px] font-bold text-white">
                {candidates.length}
              </span>
            )}
          </button>
          <button
            type="button"
            onClick={openAddModal}
            className="inline-flex items-center gap-2 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
          >
            <Plus className="h-4 w-4" />
            Add Recurring Bill
          </button>
        </div>
      </div>

      {error && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-500 dark:text-rose-400">
          <span>{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="rounded p-0.5 hover:bg-rose-500/20"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* KPIs */}
      <div data-ai-target="bills-kpis" className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <KpiCard
          label={`Due in ${formatMonthLabel(month).split(' ')[0]} (Net)`}
          value={formatMoney(dueNet)}
          subtext={
            dueOffsets > 0
              ? `Gross ${formatMoney(dueGross)} • -${formatMoney(dueOffsets)} credits • ${dueBills.length} due`
              : `${dueBills.length} due this month${offCycleBills.length > 0 ? ` • ${offCycleBills.length} off-cycle` : ''}`
          }
          icon={<CalendarClock className="h-4 w-4" />}
          accent="indigo"
        />
        <KpiCard
          label="Paid This Month"
          value={formatMoney(paidNet)}
          subtext={`${paidCount} of ${dueBills.length} paid • Remaining ${formatMoney(Math.max(0, dueNet - paidNet))}`}
          icon={<CheckCircle2 className="h-4 w-4" />}
          accent="emerald"
        />
        <KpiCard
          label="Monthly Run-Rate (All)"
          value={formatMoney(monthlyRunRate)}
          subtext={`${formatMoney(annualizedTotal)}/yr across ${bills.length} active bill${bills.length === 1 ? '' : 's'}`}
          icon={<Repeat className="h-4 w-4" />}
          accent="sky"
        />
        <KpiCard
          label="Attention Needed"
          value={String(attentionCount)}
          subtext={alertSubtext}
          icon={<AlertTriangle className="h-4 w-4" />}
          accent={overdueCount > 0 ? 'rose' : attentionCount > 0 ? 'amber' : 'emerald'}
        />
      </div>

      {/* Data freshness info banner when statements haven't caught up to due dates */}
      {awaitingBills.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-amber-500/25 bg-amber-500/8 px-4 py-3 text-xs text-amber-700 dark:text-amber-300">
          <div className="flex items-start gap-2.5">
            <Clock className="mt-0.5 h-4 w-4 shrink-0 text-amber-500" />
            <div>
              <strong>
                {awaitingBills.length} bill{awaitingBills.length === 1 ? '' : 's'} awaiting
                statement verification
              </strong>
              <span className="text-amber-700/85 dark:text-amber-200/80">
                {latestDataThrough
                  ? ` — transactions are currently imported through ${formatIsoDate(latestDataThrough, { includeYear: true })}. `
                  : ' — newer statements have not been imported yet. '}
                Bills due after that date are marked <em>Awaiting stmt</em> rather than{' '}
                <em>Overdue</em> until you import newer statements or mark them paid.
              </span>
            </div>
          </div>
          <button
            type="button"
            onClick={() =>
              setStatusFilter((cur) => (cur === 'awaiting' ? 'all' : 'awaiting'))
            }
            className="shrink-0 rounded-lg border border-amber-500/30 bg-amber-500/15 px-2.5 py-1 text-[11px] font-semibold text-amber-700 hover:bg-amber-500/25 dark:text-amber-300"
          >
            {statusFilter === 'awaiting' ? 'Show All' : `Filter (${awaitingBills.length})`}
          </button>
        </div>
      )}

      {/* Auto-Discovery Panel */}
      {discoverOpen && (candidates.length > 0 || scanNotice || dismissedCount > 0) && (
        <BillDiscoveryPanel
          candidates={candidates}
          drafts={drafts}
          dismissedCount={dismissedCount}
          scanning={scanning}
          busyKey={busyKey}
          bulkApproving={bulkApproving}
          scanNotice={scanNotice}
          categories={categories}
          accounts={accounts}
          onUpdateDraft={updateDraft}
          onApproveCandidate={(c) => void handleApproveCandidate(c)}
          onDismissCandidate={(c) => void handleDismissCandidate(c)}
          onApproveSelected={() => void handleApproveSelected()}
          onResetDismissed={() => void handleResetDismissed()}
          onRescan={() => void runDiscovery(true)}
          onClose={() => setDiscoverOpen(false)}
        />
      )}

      {/* Controls: Cadence filter + Status filter + Group/Sort/Search/Chart */}
      <div className="space-y-3 rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-slate-800/80 dark:bg-slate-900/70">
        {/* Top row: Group by, Sort by, Search, Chart */}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-2">
            {/* Group By */}
            <div className="inline-flex items-center rounded-xl border border-slate-200 bg-slate-50 p-0.5 dark:border-slate-800 dark:bg-slate-950">
              <span className="inline-flex items-center gap-1 px-2 text-[11px] font-medium text-slate-500">
                <Layers className="h-3.5 w-3.5" />
                Group:
              </span>
              {(
                [
                  { key: 'cadence', label: 'Cadence' },
                  { key: 'category', label: 'Category' },
                  { key: 'status', label: 'Status' },
                  { key: 'none', label: 'Flat' },
                ] as { key: GroupByMode; label: string }[]
              ).map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  onClick={() => setGroupBy(opt.key)}
                  className={`rounded-lg px-2.5 py-1 text-xs font-semibold transition ${
                    groupBy === opt.key
                      ? 'bg-indigo-600 text-white shadow-xs'
                      : 'text-slate-600 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-100'
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>

            {/* Sort By */}
            <label className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1 text-xs dark:border-slate-800 dark:bg-slate-950">
              <ArrowUpDown className="h-3.5 w-3.5 text-slate-400" />
              <span className="text-[11px] font-medium text-slate-500">Sort:</span>
              <select
                value={sortBy}
                onChange={(e) => setSortBy(e.target.value as SortByMode)}
                className="bg-transparent text-xs font-semibold text-slate-700 focus:outline-none dark:text-slate-200"
              >
                <option value="due_date">Next Due Date</option>
                <option value="urgency">Urgency</option>
                <option value="amount_desc">Amount (High → Low)</option>
                <option value="monthly_eq_desc">Monthly Run-Rate</option>
                <option value="name">Name (A → Z)</option>
              </select>
            </label>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {/* Search */}
            <div className="relative">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400" />
              <input
                type="text"
                placeholder="Filter bills..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="w-44 rounded-xl border border-slate-200 bg-slate-50 py-1.5 pl-8 pr-7 text-xs text-slate-800 placeholder:text-slate-400 focus:border-indigo-500 focus:outline-none dark:border-slate-800 dark:bg-slate-950 dark:text-slate-100"
              />
              {search && (
                <button
                  type="button"
                  onClick={() => setSearch('')}
                  className="absolute right-2 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-200"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>

            <button
              type="button"
              onClick={() => setShowChart((s) => !s)}
              className={`inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold transition ${
                showChart
                  ? 'bg-indigo-600 text-white'
                  : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300 dark:hover:bg-slate-800'
              }`}
            >
              <BarChart3 className="h-3.5 w-3.5" />
              {showChart ? 'Hide Chart' : 'Cost Chart'}
            </button>
          </div>
        </div>

        {/* Bottom row: Status pills + Cadence pills */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200/70 pt-3 dark:border-slate-800/80">
          <div className="flex flex-wrap items-center gap-1.5">
            {statusChips.map((chip) => (
              <button
                key={chip.key}
                type="button"
                onClick={() => setStatusFilter(chip.key)}
                className={`rounded-xl px-2.5 py-1 text-xs font-semibold transition ${
                  statusFilter === chip.key
                    ? 'bg-indigo-600 text-white'
                    : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-950/60 dark:text-slate-300 dark:hover:bg-slate-800'
                }`}
              >
                {chip.label} ({chip.count})
              </button>
            ))}
          </div>

          {activeFrequencies.length > 1 && (
            <div className="flex flex-wrap items-center gap-1">
              <span className="mr-1 text-[11px] font-medium text-slate-500">Cadence:</span>
              <button
                type="button"
                onClick={() => setFrequencyFilter('all')}
                className={`rounded-lg px-2 py-0.5 text-[11px] font-semibold transition ${
                  frequencyFilter === 'all'
                    ? 'bg-slate-900 text-white dark:bg-slate-100 dark:text-slate-900'
                    : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                }`}
              >
                All
              </button>
              {activeFrequencies.map((freq) => {
                const meta = FREQUENCY_META[freq];
                const active = frequencyFilter === freq;
                return (
                  <button
                    key={freq}
                    type="button"
                    onClick={() => setFrequencyFilter(active ? 'all' : freq)}
                    className={`rounded-lg px-2 py-0.5 text-[11px] font-semibold transition ${
                      active
                        ? 'bg-indigo-600 text-white'
                        : `${meta.badgeClass} hover:opacity-80`
                    }`}
                  >
                    {meta.label} ({frequencyCounts[freq]})
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* Breakdown Chart */}
      {showChart && (
        <div
          data-ai-target="bills-chart"
          className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
        >
          <div className="mb-3 flex items-center justify-between">
            <div>
              <h2 className="text-sm font-semibold">
                Recurring Bills Cost Breakdown ({formatMonthLabel(month)})
              </h2>
              <p className="text-[11px] text-slate-500">
                Top recurring bills normalized to monthly equivalent net cost vs. credit-card
                offsets
              </p>
            </div>
            <button
              type="button"
              onClick={() => setShowChart(false)}
              className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
          <BillsBreakdownChart bills={visibleBills} />
        </div>
      )}

      {/* Grouped Bills Tables */}
      <div data-ai-target="bills-list" className="space-y-4">
        {visibleBills.length === 0 ? (
          <div className="rounded-2xl border border-slate-200/80 bg-white px-6 py-12 text-center text-xs text-slate-500 dark:border-slate-800/80 dark:bg-slate-900/80">
            {bills.length === 0 ? (
              <>
                No recurring bills configured yet. Click <strong>Auto-Find Bills</strong> above to
                discover them from your transactions!
              </>
            ) : (
              <div className="space-y-2">
                <p>
                  No bills match the current filters for {formatMonthLabel(month)}.
                </p>
                <button
                  type="button"
                  onClick={() => {
                    setStatusFilter('all');
                    setFrequencyFilter('all');
                    setSearch('');
                  }}
                  className="rounded-lg bg-indigo-500/15 px-3 py-1 font-semibold text-indigo-500 hover:bg-indigo-500/25 dark:text-indigo-400"
                >
                  Clear Filters
                </button>
              </div>
            )}
          </div>
        ) : (
          groups.map((group) => {
            const collapsed = Boolean(collapsedGroups[group.key]);
            return (
              <div
                key={group.key}
                className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white dark:border-slate-800/80 dark:bg-slate-900/80"
              >
                {groupBy !== 'none' && (
                  <button
                    type="button"
                    onClick={() => toggleGroup(group.key)}
                    className="flex w-full flex-wrap items-center justify-between gap-2 border-b border-slate-200/80 bg-slate-50/80 px-4 py-2.5 text-left transition hover:bg-slate-100/80 dark:border-slate-800 dark:bg-slate-950/60 dark:hover:bg-slate-900"
                  >
                    <div className="flex items-center gap-2.5">
                      {collapsed ? (
                        <ChevronRight className="h-4 w-4 text-slate-400" />
                      ) : (
                        <ChevronDown className="h-4 w-4 text-slate-400" />
                      )}
                      <span className={`h-2 w-2 rounded-full ${group.dotClass}`} />
                      <span className="text-xs font-bold tracking-tight">{group.title}</span>
                      <span className="rounded-full bg-slate-200/80 px-2 py-0.5 font-mono-num text-[10px] font-semibold text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                        {group.items.length}
                      </span>
                      {group.subtitle && (
                        <span className="hidden text-[11px] text-slate-500 sm:inline">
                          · {group.subtitle}
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-4 font-mono-num text-[11px]">
                      {group.dueCount > 0 ? (
                        <span className="text-slate-600 dark:text-slate-300">
                          Due this mo:{' '}
                          <strong className="text-slate-900 dark:text-white">
                            {formatMoney(group.dueNetCents)}
                          </strong>
                        </span>
                      ) : (
                        <span className="text-slate-400">None due this mo</span>
                      )}
                      <span className="text-slate-500">
                        Run-rate:{' '}
                        <strong className="text-slate-700 dark:text-slate-200">
                          {formatMoney(group.monthlyEqCents)}/mo
                        </strong>
                      </span>
                    </div>
                  </button>
                )}

                {!collapsed && (
                  <div className="overflow-x-auto">
                    <table className="w-full text-left text-xs">
                      <thead className="border-b border-slate-200 bg-slate-50/60 text-[11px] uppercase text-slate-500 dark:border-slate-800 dark:bg-slate-950/40">
                        <tr>
                          <th className="px-4 py-2.5">Bill &amp; Schedule</th>
                          <th className="px-4 py-2.5">Due / Next Due</th>
                          <th className="px-4 py-2.5">Status</th>
                          <th className="px-4 py-2.5 text-right">6M Avg</th>
                          <th className="px-4 py-2.5 text-right">Net Amount</th>
                          <th className="px-4 py-2.5 text-right">Actions</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-slate-200/80 dark:divide-slate-800">
                        {group.items.map((item) => (
                          <BillRow
                            key={item.bill.id}
                            item={item}
                            busy={busyBillId === item.bill.id}
                            showCadenceBadge={groupBy !== 'cadence'}
                            onMarkPaid={(it) => void handleMarkPaid(it)}
                            onUnmarkPaid={(it) => void handleUnmarkPaid(it)}
                            onSyncDueDay={(it, td) => void handleSyncDueDay(it, td)}
                            onEdit={openEditModal}
                            onDelete={(id) => void handleDelete(id)}
                            onOpenTransactions={onOpenTransactions}
                          />
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            );
          })
        )}
      </div>

      <BillFormModal
        open={modalOpen}
        editing={!!editingBillId}
        form={form}
        categories={categories}
        accounts={accounts}
        submitting={savingBill}
        error={modalError}
        onChangeForm={setForm}
        onClose={() => {
          setModalOpen(false);
          setEditingBillId(null);
          setModalError(null);
        }}
        onSubmit={handleSaveBill}
      />
    </div>
  );
}
