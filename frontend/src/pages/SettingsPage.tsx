import React, { useCallback, useEffect, useState } from 'react';
import {
  Check,
  Copy,
  Database,
  Home,
  KeyRound,
  Plug,
  RefreshCw,
  Server,
  Shield,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { api } from '../lib/api';
import { useAiStatus } from '../lib/aiContext';
import type {
  AiProviderKind,
  AiStatus,
  ApiTokenRow,
  SettingsTabKey,
  SystemInfo,
} from '../lib/types';
import { LedgerSetupTabs } from '../components/settings/LedgerSetupTabs';

const SETTINGS_TABS: [SettingsTabKey, string, string][] = [
  ['general', 'General', 'Storage paths, demo data, and your admin password'],
  ['categories', 'Categories', 'Spending and income categories used across the ledger and budgets'],
  ['rules', 'Categorization Rules', 'Deterministic rules that assign categories to imported transactions'],
  ['parsers', 'Parser Profiles', 'Saved CSV/PDF column mappings for statement imports'],
  ['integrations', 'Integrations & AI', 'Home Assistant tokens, AI provider, and data sources'],
];

interface SettingsPageProps {
  onDataChanged: () => void;
  initialTab?: SettingsTabKey;
  intentVersion?: number;
}

export function SettingsPage({
  onDataChanged,
  initialTab = 'general',
  intentVersion = 0,
}: SettingsPageProps) {
  const [tab, setTab] = useState<SettingsTabKey>(initialTab);
  useEffect(() => {
    setTab(initialTab);
  }, [initialTab, intentVersion]);

  const { aiStatus, setAiStatus } = useAiStatus();
  const [sysInfo, setSysInfo] = useState<SystemInfo | null>(null);
  const [tokens, setTokens] = useState<ApiTokenRow[]>([]);
  const [providers, setProviders] = useState<
    { id: string; name: string; status: string; description: string; requires_bank_login: boolean }[]
  >([]);

  const [newTokenName, setNewTokenName] = useState('Home Assistant Pi');
  const [revealedToken, setRevealedToken] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const [aiProvider, setAiProvider] = useState<AiProviderKind>(aiStatus?.provider ?? 'disabled');
  const [geminiKey, setGeminiKey] = useState('');
  const [openaiBaseUrl, setOpenaiBaseUrl] = useState(
    aiStatus?.openai_base_url || 'http://localhost:11434/v1'
  );
  const [openaiApiKey, setOpenaiApiKey] = useState('');
  const [openaiModel, setOpenaiModel] = useState(aiStatus?.openai_model ?? '');
  const [savingAi, setSavingAi] = useState(false);
  const [refreshingModels, setRefreshingModels] = useState(false);

  const [pwForm, setPwForm] = useState({ current: '', next: '' });
  const [notice, setNotice] = useState<string | null>(null);

  const syncAiFormFromStatus = useCallback(
    (ai: AiStatus) => {
      setAiStatus(ai);
      setAiProvider(ai.provider);
      if (ai.openai_base_url) setOpenaiBaseUrl(ai.openai_base_url);
      if (ai.openai_model !== undefined) setOpenaiModel(ai.openai_model ?? '');
    },
    [setAiStatus]
  );

  useEffect(() => {
    if (!aiStatus) return;
    setAiProvider(aiStatus.provider);
    if (aiStatus.openai_base_url) setOpenaiBaseUrl(aiStatus.openai_base_url);
    if (aiStatus.openai_model !== undefined) setOpenaiModel(aiStatus.openai_model ?? '');
  }, [aiStatus]);

  const load = useCallback(async () => {
    const [sys, toks, prov] = await Promise.all([
      api.systemInfo(),
      api.listTokens(),
      api.providers(),
    ]);
    setSysInfo(sys);
    setTokens(toks);
    setProviders(prov.providers);
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const handleCreateToken = async (e: React.FormEvent) => {
    e.preventDefault();
    const res = await api.createToken(newTokenName);
    setRevealedToken(res.raw_token);
    setNewTokenName('');
    await load();
  };

  const handleSaveAiConfig = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingAi(true);
    try {
      const payload: {
        provider: AiProviderKind;
        api_key?: string;
        openai_base_url?: string;
        openai_api_key?: string;
        openai_model?: string;
      } = { provider: aiProvider };

      if (aiProvider === 'gemini' && geminiKey.trim()) {
        payload.api_key = geminiKey.trim();
      }
      if (aiProvider === 'openai_compatible') {
        payload.openai_base_url = openaiBaseUrl.trim();
        payload.openai_model = openaiModel.trim();
        if (openaiApiKey.trim()) {
          payload.openai_api_key = openaiApiKey.trim();
        }
      }

      const res = await api.updateAiConfig(payload);
      syncAiFormFromStatus(res);
      onDataChanged();
      setGeminiKey('');
      setOpenaiApiKey('');
      setNotice(
        res.enabled
          ? res.provider === 'openai_compatible'
            ? `OpenAI-compatible AI enabled (${res.analysis_model ?? 'auto'} @ ${res.openai_base_url ?? ''}). All AI features now route through this server.`
            : `Gemini enabled (auto-selected: ${res.analysis_model ?? 'auto'} / ${res.fast_model ?? 'auto'}).`
          : 'AI disabled — running 100% deterministic local mode.'
      );
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Failed updating AI settings');
    } finally {
      setSavingAi(false);
    }
  };

  const handleRefreshModels = async () => {
    setRefreshingModels(true);
    try {
      const res = await api.refreshAiModels();
      syncAiFormFromStatus(res);
      onDataChanged();
      setNotice(
        res.provider === 'openai_compatible'
          ? `Discovered ${res.available_count} model(s) at ${res.openai_base_url ?? 'server'}. Active: ${res.analysis_model ?? 'none'}.`
          : `Discovered ${res.available_count} active Gemini models. Analysis: ${res.analysis_model ?? 'auto'}, Fast tasks: ${res.fast_model ?? 'auto'}.`
      );
    } finally {
      setRefreshingModels(false);
    }
  };

  const handleDisableAi = async () => {
    const res = await api.updateAiConfig({ provider: 'disabled' });
    syncAiFormFromStatus(res);
    onDataChanged();
    setNotice('AI disabled — running 100% deterministic local mode.');
  };

  const handleChangePassword = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await api.changePassword({ current_password: pwForm.current, new_password: pwForm.next });
      setPwForm({ current: '', next: '' });
      setNotice('Password updated successfully.');
    } catch (err) {
      setNotice(err instanceof Error ? err.message : 'Password change failed');
    }
  };

  const appOrigin =
    typeof window !== 'undefined' ? window.location.origin : 'https://your-homebudget-host';
  const haYamlSnippet = `rest:
  - resource: ${appOrigin}/api/v1/integrations/home-assistant/summary
    scan_interval: 300
    headers:
      Authorization: "Bearer ${revealedToken ?? '<YOUR_API_TOKEN>'}"
    sensor:
      - name: "HomeBudget Net Worth"
        value_template: "{{ value_json.net_worth_dollars }}"
        unit_of_measurement: "USD"
        device_class: monetary
      - name: "HomeBudget MTD Spending"
        value_template: "{{ value_json.mtd_spending_dollars }}"
        unit_of_measurement: "USD"
        device_class: monetary
      - name: "HomeBudget Pending Inbox"
        value_template: "{{ value_json.pending_inbox_documents }}"`;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Settings</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            {SETTINGS_TABS.find((t) => t[0] === tab)?.[2]}
          </p>
        </div>

        <div className="flex flex-wrap gap-1 rounded-xl border border-slate-200 bg-white p-1 dark:border-slate-800 dark:bg-slate-900">
          {SETTINGS_TABS.map(([k, label]) => (
            <button
              key={k}
              type="button"
              onClick={() => {
                setTab(k);
                setNotice(null);
              }}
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
        <div className="rounded-xl border border-indigo-500/30 bg-indigo-500/10 px-4 py-2.5 text-xs text-indigo-300">
          {notice}
        </div>
      )}

      {(tab === 'categories' || tab === 'rules' || tab === 'parsers') && (
        <LedgerSetupTabs tab={tab} onNotice={setNotice} />
      )}

      {tab === 'general' && (
        <>
        {/* System & Synology Paths + Demo Controls */}
        <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80">
          <div className="mb-3 flex items-center gap-2">
            <Server className="h-4 w-4 text-indigo-400" />
            <h2 className="text-base font-semibold">Storage, Watched Folder & Runtime</h2>
          </div>
          {sysInfo && (
            <div className="grid gap-3 text-xs sm:grid-cols-2 lg:grid-cols-3">
              <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                <div className="text-slate-500">Watched Inbox Folder</div>
                <div className="mt-1 font-mono text-[11px]">{sysInfo.inbox_dir}</div>
                <div className="mt-1 text-[11px] text-slate-500">
                  Polled every {sysInfo.watch_interval_secs}s
                </div>
              </div>
              <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                <div className="text-slate-500">SQLite Database (WAL)</div>
                <div className="mt-1 font-mono text-[11px]">{sysInfo.db_path}</div>
                <div className="mt-1 text-[11px] text-slate-500">
                  {sysInfo.transaction_count} transactions • {sysInfo.document_count} archived docs
                </div>
              </div>
              <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950">
                <div className="text-slate-500">Deterministic PDF Engine</div>
                <div className="mt-1 font-semibold">
                  {sysInfo.pdftotext_available ? (
                    <span className="text-emerald-400">pdftotext (poppler) Ready</span>
                  ) : (
                    <span className="text-amber-400">pdftotext not found in PATH</span>
                  )}
                </div>
                <div className="mt-1 text-[11px] text-slate-500">HomeBudget v{sysInfo.version}</div>
              </div>
            </div>
          )}

          <div className="mt-4 flex flex-wrap gap-2 border-t border-slate-200 pt-4 dark:border-slate-800">
            <button
              onClick={async () => {
                await api.loadDemoData();
                await load();
                onDataChanged();
                setNotice('Loaded 6-month demo dataset!');
              }}
              className="inline-flex items-center gap-2 rounded-xl border border-slate-300 px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              <Database className="h-3.5 w-3.5" />
              Load Demo Dataset
            </button>
            <button
              onClick={async () => {
                if (!confirm('Clear all accounts, transactions, paystubs, bills, and documents?'))
                  return;
                await api.clearDemoData();
                await load();
                onDataChanged();
                setNotice('Cleared all financial data.');
              }}
              className="inline-flex items-center gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2 text-xs font-semibold text-rose-400 hover:bg-rose-500/20"
            >
              <Trash2 className="h-3.5 w-3.5" />
              Clear All Financial Data
            </button>
          </div>
        </div>

        <div className="max-w-xl rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80">
          <div className="mb-3 flex items-center gap-2">
            <Shield className="h-4 w-4 text-indigo-400" />
            <h2 className="text-base font-semibold">Change Local Admin Password</h2>
          </div>
          <form onSubmit={handleChangePassword} className="space-y-3">
            <input
              type="password"
              required
              placeholder="Current password"
              value={pwForm.current}
              onChange={(e) => setPwForm({ ...pwForm, current: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
            <input
              type="password"
              required
              minLength={8}
              placeholder="New password (min 8 chars)"
              value={pwForm.next}
              onChange={(e) => setPwForm({ ...pwForm, next: e.target.value })}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
            <button
              type="submit"
              className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
            >
              Update Password
            </button>
          </form>
        </div>
        </>
      )}

      {tab === 'integrations' && (
        <>
        {/* Home Assistant Integration */}
        <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80">
          <div className="mb-3 flex items-center gap-2">
            <Home className="h-4 w-4 text-sky-400" />
            <h2 className="text-base font-semibold">Home Assistant Integration & API Tokens</h2>
          </div>

          <form onSubmit={handleCreateToken} className="mb-4 flex flex-wrap gap-2">
            <input
              type="text"
              required
              placeholder="Token label (e.g. Home Assistant Pi)"
              value={newTokenName}
              onChange={(e) => setNewTokenName(e.target.value)}
              className="flex-1 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            />
            <button
              type="submit"
              className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
            >
              <KeyRound className="h-3.5 w-3.5" />
              Generate Token
            </button>
          </form>

          {revealedToken && (
            <div className="mb-4 rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-3 text-xs">
              <div className="font-semibold text-emerald-400">
                Copy this API token now — it won&apos;t be shown again:
              </div>
              <div className="mt-1.5 flex items-center justify-between gap-2 rounded-lg bg-slate-950 px-3 py-2 font-mono text-[11px] text-slate-100">
                <span className="truncate">{revealedToken}</span>
                <button
                  onClick={() => {
                    void navigator.clipboard.writeText(revealedToken);
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  }}
                  className="text-indigo-400"
                >
                  {copied ? <Check className="h-4 w-4" /> : <Copy className="h-4 w-4" />}
                </button>
              </div>
            </div>
          )}

          {tokens.length > 0 && (
            <div className="mb-4 space-y-2">
              {tokens.map((t) => (
                <div
                  key={t.id}
                  className="flex items-center justify-between rounded-xl border border-slate-800 px-3 py-2 text-xs"
                >
                  <div>
                    <span className="font-semibold">{t.name}</span>{' '}
                    <span className="font-mono text-slate-500">({t.token_prefix}…)</span>
                    {t.last_used_at && (
                      <span className="ml-2 text-[11px] text-slate-500">
                        Last used {t.last_used_at}
                      </span>
                    )}
                  </div>
                  <button
                    onClick={async () => {
                      await api.revokeToken(t.id);
                      await load();
                    }}
                    className="text-rose-400 hover:underline"
                  >
                    Revoke
                  </button>
                </div>
              ))}
            </div>
          )}

          <div className="text-xs font-medium text-slate-400">
            Home Assistant <code className="font-mono">configuration.yaml</code> snippet:
          </div>
          <pre className="mt-1.5 overflow-x-auto rounded-xl bg-slate-950 p-3 font-mono text-[11px] text-slate-300">
            {haYamlSnippet}
          </pre>
        </div>

        {/* AI Assistant & Inference Provider Config */}
        <div
          data-ai-target="settings-ai"
          className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80"
        >
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Sparkles className="h-4 w-4 text-indigo-400" />
              <h2 className="text-base font-semibold">AI Assistant &amp; Inference Provider</h2>
            </div>
            <span
              className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                aiStatus?.enabled
                  ? 'bg-emerald-500/15 text-emerald-400'
                  : 'bg-slate-500/15 text-slate-400'
              }`}
            >
              {aiStatus?.enabled
                ? aiStatus.provider === 'openai_compatible'
                  ? `OpenAI-Compatible (${aiStatus.source})`
                  : `Google Gemini (${aiStatus.source})`
                : 'Disabled (100% Deterministic)'}
            </span>
          </div>
          <p className="mb-4 text-xs text-slate-500">
            Powers the Interactive AI Assistant (Cmd/Ctrl+K), Overview Insights, Merchant Rule
            Suggestions, and optional PDF Assist. Route all AI features through a local
            OpenAI-compatible server (Ollama, LM Studio, llama.cpp, vLLM) or Google Gemini.
          </p>

          {/* Provider Switcher */}
          <div className="mb-4 inline-flex flex-wrap gap-1 rounded-xl border border-slate-200 p-1 dark:border-slate-800">
            {(
              [
                { key: 'disabled', label: 'Disabled' },
                { key: 'openai_compatible', label: 'Local / OpenAI-Compatible' },
                { key: 'gemini', label: 'Google Gemini' },
              ] as { key: AiProviderKind; label: string }[]
            ).map((opt) => (
              <button
                key={opt.key}
                type="button"
                onClick={() => setAiProvider(opt.key)}
                className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                  aiProvider === opt.key
                    ? 'bg-indigo-600 text-white'
                    : 'text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800'
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>

          {aiStatus?.enabled && (
            <div className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-slate-50 px-3.5 py-2.5 text-xs dark:border-slate-800 dark:bg-slate-950">
              <div className="space-y-0.5">
                {aiStatus.provider === 'openai_compatible' ? (
                  <>
                    <div>
                      <span className="text-slate-500">Endpoint:</span>{' '}
                      <strong className="font-mono text-indigo-400">
                        {aiStatus.openai_base_url ?? '—'}
                      </strong>
                    </div>
                    <div>
                      <span className="text-slate-500">Active Model:</span>{' '}
                      <strong className="font-mono text-emerald-400">
                        {aiStatus.analysis_model ?? 'Not discovered yet'}
                      </strong>
                      {aiStatus.available_count > 0 && (
                        <span className="ml-2 text-[11px] text-slate-500">
                          ({aiStatus.available_count} model{aiStatus.available_count === 1 ? '' : 's'}{' '}
                          found)
                        </span>
                      )}
                    </div>
                  </>
                ) : (
                  <>
                    <div>
                      <span className="text-slate-500">Assistant &amp; Insights (Auto):</span>{' '}
                      <strong className="font-mono text-indigo-400">
                        {aiStatus.analysis_model ?? 'auto'}
                      </strong>
                    </div>
                    <div>
                      <span className="text-slate-500">Rules &amp; PDF Assist (Auto):</span>{' '}
                      <strong className="font-mono text-emerald-400">
                        {aiStatus.fast_model ?? 'auto'}
                      </strong>
                      {aiStatus.available_count > 0 && (
                        <span className="ml-2 text-[11px] text-slate-500">
                          ({aiStatus.available_count} live models discovered)
                        </span>
                      )}
                    </div>
                  </>
                )}
              </div>
              <button
                type="button"
                onClick={handleRefreshModels}
                disabled={refreshingModels}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 px-3 py-1.5 text-[11px] font-semibold hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${refreshingModels ? 'animate-spin' : ''}`} />
                Discover Models
              </button>
            </div>
          )}

          <form onSubmit={handleSaveAiConfig} className="space-y-3">
            {aiProvider === 'openai_compatible' && (
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="sm:col-span-2">
                  <label className="mb-1 block text-[11px] font-medium text-slate-500">
                    Base URL (e.g. <code className="font-mono">http://localhost:11434/v1</code> for
                    Ollama, <code className="font-mono">http://host.docker.internal:1234/v1</code>{' '}
                    for LM Studio)
                  </label>
                  <input
                    type="url"
                    required
                    placeholder="http://localhost:11434/v1"
                    value={openaiBaseUrl}
                    onChange={(e) => setOpenaiBaseUrl(e.target.value)}
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-xs dark:border-slate-700 dark:bg-slate-950"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-[11px] font-medium text-slate-500">
                    Model Name (leave blank to auto-pick from <code className="font-mono">/models</code>)
                  </label>
                  <input
                    type="text"
                    list="discovered-openai-models"
                    placeholder="e.g. qwen2.5:14b, llama3.1:8b, gpt-4o-mini"
                    value={openaiModel}
                    onChange={(e) => setOpenaiModel(e.target.value)}
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-xs dark:border-slate-700 dark:bg-slate-950"
                  />
                  {aiStatus?.available_models && aiStatus.available_models.length > 0 && (
                    <datalist id="discovered-openai-models">
                      {aiStatus.available_models.map((m) => (
                        <option key={m} value={m} />
                      ))}
                    </datalist>
                  )}
                </div>
                <div>
                  <label className="mb-1 block text-[11px] font-medium text-slate-500">
                    API Key (optional for local Ollama / llama.cpp)
                  </label>
                  <input
                    type="password"
                    placeholder={
                      aiStatus?.openai_has_api_key
                        ? '•••••••• (saved — leave blank to keep)'
                        : 'Optional Bearer token'
                    }
                    value={openaiApiKey}
                    onChange={(e) => setOpenaiApiKey(e.target.value)}
                    className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
                  />
                </div>
              </div>
            )}

            {aiProvider === 'gemini' && (
              <div>
                <label className="mb-1 block text-[11px] font-medium text-slate-500">
                  Google Gemini API Key
                </label>
                <input
                  type="password"
                  placeholder={
                    aiStatus?.gemini_configured
                      ? '•••••••• (saved — leave blank to keep existing key)'
                      : 'Paste GEMINI_API_KEY...'
                  }
                  value={geminiKey}
                  onChange={(e) => setGeminiKey(e.target.value)}
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
                />
              </div>
            )}

            <div className="flex flex-wrap gap-2">
              <button
                type="submit"
                disabled={savingAi}
                className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                {savingAi ? 'Saving...' : 'Save AI Configuration'}
              </button>
              {aiStatus?.enabled && (
                <button
                  type="button"
                  onClick={handleDisableAi}
                  className="rounded-xl border border-slate-300 px-3 py-2 text-xs text-slate-500 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-400 dark:hover:bg-slate-800"
                >
                  Disable AI
                </button>
              )}
            </div>
          </form>
        </div>

        <div className="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-slate-800/80 dark:bg-slate-900/80">
          <div className="mb-3 flex items-center gap-2">
            <Plug className="h-4 w-4 text-emerald-400" />
            <h2 className="text-base font-semibold">Ingestion & Future Bank Sync Providers</h2>
          </div>
          <div className="space-y-3">
            {providers.map((p) => (
              <div key={p.id} className="rounded-xl border border-slate-800 p-3 text-xs">
                <div className="flex items-center justify-between">
                  <span className="font-semibold">{p.name}</span>
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                      p.status === 'active'
                        ? 'bg-emerald-500/15 text-emerald-400'
                        : 'bg-slate-500/15 text-slate-400'
                    }`}
                  >
                    {p.status}
                  </span>
                </div>
                <p className="mt-1 text-[11px] text-slate-500">{p.description}</p>
              </div>
            ))}
          </div>
        </div>
        </>
      )}
    </div>
  );
}
