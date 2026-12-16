import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowUpRight,
  Compass,
  Loader2,
  RotateCcw,
  Send,
  Settings,
  Sparkles,
  Square,
  Undo2,
  X,
} from 'lucide-react';
import { api } from '../lib/api';
import type {
  AiChatHistoryItem,
  AiProviderKind,
  AiStatus,
  PageKey,
  UiContextSnapshot,
  UiNavigationAction,
} from '../lib/types';

interface ChatEntry {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  actions?: UiNavigationAction[];
  primaryAction?: UiNavigationAction | null;
  toolsUsed?: string[];
  modelUsed?: string;
  provider?: AiProviderKind;
  error?: boolean;
}

interface AiAssistantDrawerProps {
  open: boolean;
  onClose: () => void;
  aiStatus: AiStatus | null;
  uiContext: UiContextSnapshot;
  autoNavigate: boolean;
  onToggleAutoNavigate: () => void;
  canUndoNavigation: boolean;
  onUndoNavigation: () => void;
  onExecuteNavigation: (action: UiNavigationAction, isAuto: boolean) => void;
  onOpenSettings: () => void;
}

const STARTER_PROMPTS_BY_PAGE: Record<PageKey, string[]> = {
  dashboard: [
    'Where did my spending increase the most recently?',
    'Show me a monthly chart of my Groceries spending over the last 6 months',
    'What is my savings rate across the last 6 months?',
    'Which recurring bills had price spikes this month?',
  ],
  transactions: [
    'Break down my top merchants by spending',
    'Show my largest expenses over $200 sorted biggest first',
    'Chart my Dining spending month by month',
    'How many transactions are still uncategorized?',
  ],
  networth: [
    'How has my net worth grown over all available history?',
    'Break down my assets versus liabilities by account',
    'What is my total liquid cash right now?',
    'How much do I have in investments and retirement accounts?',
  ],
  investments: [
    'Break down my asset allocation and top holdings across all accounts',
    'How much have I contributed and received in employer match YTD?',
    'What is my unrealized gain/loss and estimated annual dividend income?',
    'Compare my Tax-Free Roth, Tax-Deferred, and Taxable balances',
  ],
  mortgage: [
    'What is my current mortgage balance, APR, and monthly payment split?',
    'How much principal and interest have I paid YTD?',
    'How has my mortgage balance changed across statements?',
    'What is my current escrow balance and monthly escrow payment?',
  ],
  paystubs: [
    'What is my effective tax rate on paystubs this year?',
    'Show my paycheck-by-paycheck trend this year',
    'How much have I saved in 401(k), HSA, and employer match?',
    'What is my average net take-home per paycheck?',
  ],
  taxes: [
    'Am I on track to max out my 401(k) and HSA IRS limits?',
    'Compare my year-over-year AGI and effective federal tax rate',
    'Do my paystubs match my W-2 federal withholdings?',
    'How much mortgage interest did I pay YTD?',
  ],
  bills: [
    'Which recurring bills have drift anomalies right now?',
    'Show a breakdown chart of my recurring bills and card credits',
    'How much do my credit card offsets save me each month?',
    'Which bills are still unpaid or overdue this month?',
  ],
  documents: [
    'How many documents are waiting in my inbox right now?',
    'What is my latest mortgage statement balance and date?',
    'Summarize my spending and savings rate for the current month',
    'Show my W-2 and 1040 tax summary',
  ],
  rules: [
    'How much uncategorized spending do I have right now?',
    'What are my total monthly category budget targets?',
    'Which spending categories are closest to or over budget?',
    'Show me my top spending categories over the last 3 months',
  ],
  inbox: [
    'How many documents are waiting in my inbox?',
    'Summarize my spending and savings rate for the current month',
    'What is my current net worth?',
    'Are there any overdue bills this month?',
  ],
  settings: [
    'Give me a complete snapshot of my finances right now',
    'Show my net worth history over the last 12 months',
    'What were my top 5 spending categories this year?',
    'Check if any recurring bills jumped in price',
  ],
};

function renderInlineMarkdown(text: string): React.ReactNode[] {
  const parts = text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g);
  return parts.map((part, idx) => {
    if (part.startsWith('**') && part.endsWith('**') && part.length > 4) {
      return (
        <strong key={idx} className="font-semibold text-slate-900 dark:text-white">
          {part.slice(2, -2)}
        </strong>
      );
    }
    if (part.startsWith('`') && part.endsWith('`') && part.length > 2) {
      return (
        <code
          key={idx}
          className="rounded bg-slate-200/80 px-1 py-0.5 font-mono text-[11px] dark:bg-slate-800"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    return <React.Fragment key={idx}>{part}</React.Fragment>;
  });
}

function FormattedAnswer({ text }: { text: string }) {
  const lines = text.split('\n');
  const elements: React.ReactNode[] = [];
  let listItems: string[] = [];

  const flushList = (keyPrefix: string) => {
    if (listItems.length === 0) return;
    elements.push(
      <ul key={keyPrefix} className="my-1.5 list-disc space-y-1 pl-4">
        {listItems.map((item, i) => (
          <li key={i}>{renderInlineMarkdown(item)}</li>
        ))}
      </ul>
    );
    listItems = [];
  };

  lines.forEach((line, idx) => {
    const trimmed = line.trim();
    if (/^[-*•]\s+/.test(trimmed)) {
      listItems.push(trimmed.replace(/^[-*•]\s+/, ''));
    } else {
      flushList(`list-${idx}`);
      if (trimmed.length > 0) {
        elements.push(
          <p key={`p-${idx}`} className="my-1 leading-relaxed">
            {renderInlineMarkdown(trimmed)}
          </p>
        );
      }
    }
  });
  flushList('list-end');

  return <div className="space-y-0.5 text-xs">{elements}</div>;
}

export function AiAssistantDrawer({
  open,
  onClose,
  aiStatus,
  uiContext,
  autoNavigate,
  onToggleAutoNavigate,
  canUndoNavigation,
  onUndoNavigation,
  onExecuteNavigation,
  onOpenSettings,
}: AiAssistantDrawerProps) {
  const [messages, setMessages] = useState<ChatEntry[]>([]);
  const [input, setInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [statusText, setStatusText] = useState<string | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const bottomRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLTextAreaElement | null>(null);

  const starters = useMemo(
    () => STARTER_PROMPTS_BY_PAGE[uiContext.active_page] ?? STARTER_PROMPTS_BY_PAGE.dashboard,
    [uiContext.active_page]
  );

  useEffect(() => {
    if (open) {
      window.setTimeout(() => inputRef.current?.focus(), 60);
    }
  }, [open]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages, statusText]);

  const handleStop = () => {
    abortRef.current?.abort();
    abortRef.current = null;
    setBusy(false);
    setStatusText(null);
  };

  const handleNewChat = () => {
    handleStop();
    setMessages([]);
  };

  const sendQuestion = async (rawText: string) => {
    const question = rawText.trim();
    if (!question || busy) return;

    const history: AiChatHistoryItem[] = messages
      .filter((m) => !m.error)
      .slice(-12)
      .map((m) => ({ role: m.role, content: m.content }));

    const userMsg: ChatEntry = {
      id: `u-${Date.now()}`,
      role: 'user',
      content: question,
    };
    setMessages((prev) => [...prev, userMsg]);
    setInput('');
    setBusy(true);
    setStatusText('Connecting to assistant...');

    const controller = new AbortController();
    abortRef.current = controller;

    let navigatedInStream = false;
    let receivedAnswer = false;

    try {
      await api.aiChatStream(
        {
          message: question,
          history,
          ui_context: uiContext,
        },
        (evt) => {
          if (evt.type === 'status') {
            setStatusText(evt.text);
          } else if (evt.type === 'navigate') {
            if (evt.primary && autoNavigate) {
              navigatedInStream = true;
              onExecuteNavigation(evt.action, true);
            }
          } else if (evt.type === 'answer') {
            receivedAnswer = true;
            if (evt.primary_action && autoNavigate && !navigatedInStream) {
              onExecuteNavigation(evt.primary_action, true);
            }
            setMessages((prev) => [
              ...prev,
              {
                id: `a-${Date.now()}`,
                role: 'assistant',
                content: evt.answer,
                actions: evt.actions,
                primaryAction: evt.primary_action,
                toolsUsed: evt.tools_used,
                modelUsed: evt.model_used,
                provider: evt.provider,
              },
            ]);
          } else if (evt.type === 'error') {
            receivedAnswer = true;
            setMessages((prev) => [
              ...prev,
              {
                id: `err-${Date.now()}`,
                role: 'assistant',
                content: evt.message,
                error: true,
              },
            ]);
          }
        },
        controller.signal
      );

      if (!receivedAnswer && !controller.signal.aborted) {
        setMessages((prev) => [
          ...prev,
          {
            id: `empty-${Date.now()}`,
            role: 'assistant',
            content: 'The assistant stream ended without returning a final response.',
            error: true,
          },
        ]);
      }
    } catch (err) {
      if (!controller.signal.aborted) {
        setMessages((prev) => [
          ...prev,
          {
            id: `err-${Date.now()}`,
            role: 'assistant',
            content: err instanceof Error ? err.message : 'Failed to reach AI assistant.',
            error: true,
          },
        ]);
      }
    } finally {
      abortRef.current = null;
      setBusy(false);
      setStatusText(null);
    }
  };

  if (!open) return null;

  const providerBadge = !aiStatus?.enabled
    ? 'Not Configured'
    : aiStatus.provider === 'openai_compatible'
      ? `Local/OpenAI · ${aiStatus.analysis_model ?? 'auto'}`
      : `Gemini · ${aiStatus.analysis_model ?? 'auto'}`;

  const drawerInner = (
    <div className="flex h-full flex-col bg-white text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {/* Header */}
      <div className="flex items-center justify-between gap-2 border-b border-slate-200/80 px-4 py-3 dark:border-slate-800/80">
        <div className="flex min-w-0 items-center gap-2.5">
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-indigo-500 to-sky-500 text-white shadow-sm">
            <Sparkles className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <h2 className="truncate text-sm font-bold">Financial Assistant</h2>
              <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-500 dark:bg-slate-900 dark:text-slate-400">
                Read-only
              </span>
            </div>
            <div className="truncate font-mono text-[10px] text-slate-500">{providerBadge}</div>
          </div>
        </div>

        <div className="flex items-center gap-1">
          {messages.length > 0 && (
            <button
              type="button"
              onClick={handleNewChat}
              title="New ephemeral chat"
              className="rounded-lg p-1.5 text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
            >
              <RotateCcw className="h-4 w-4" />
            </button>
          )}
          <button
            type="button"
            onClick={onClose}
            title="Close assistant (Esc)"
            className="rounded-lg p-1.5 text-slate-500 transition hover:bg-slate-100 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-800 dark:hover:text-slate-100"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {/* Auto-Navigate & Undo Controls Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200/70 bg-slate-50/80 px-4 py-2 text-[11px] dark:border-slate-800/70 dark:bg-slate-900/50">
        <button
          type="button"
          onClick={onToggleAutoNavigate}
          className={`inline-flex items-center gap-1.5 rounded-lg px-2 py-1 font-semibold transition ${
            autoNavigate
              ? 'bg-indigo-500/15 text-indigo-600 dark:text-indigo-300'
              : 'bg-slate-200/70 text-slate-500 dark:bg-slate-800 dark:text-slate-400'
          }`}
        >
          <Compass className="h-3.5 w-3.5" />
          Auto-navigate: {autoNavigate ? 'ON' : 'OFF'}
        </button>

        {canUndoNavigation ? (
          <button
            type="button"
            onClick={onUndoNavigation}
            className="inline-flex items-center gap-1 rounded-lg border border-indigo-500/30 bg-indigo-500/10 px-2 py-1 font-semibold text-indigo-600 transition hover:bg-indigo-500/20 dark:text-indigo-300"
          >
            <Undo2 className="h-3 w-3" />
            Undo last jump
          </button>
        ) : (
          <span className="text-[10px] text-slate-500">Ephemeral session</span>
        )}
      </div>

      {/* Chat Transcript or Setup Prompt */}
      <div className="flex-1 overflow-y-auto px-4 py-4">
        {!aiStatus?.enabled ? (
          <div className="rounded-2xl border border-dashed border-slate-300 bg-slate-50 p-5 text-center dark:border-slate-800 dark:bg-slate-900/60">
            <Sparkles className="mx-auto mb-2.5 h-6 w-6 text-indigo-400" />
            <h3 className="text-sm font-semibold">Enable an AI Provider</h3>
            <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
              Connect a local OpenAI-compatible server (Ollama, LM Studio, llama.cpp, vLLM) or
              Google Gemini to ask questions across all your financial data and auto-navigate the
              UI.
            </p>
            <button
              type="button"
              onClick={onOpenSettings}
              className="mt-4 inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
            >
              <Settings className="h-3.5 w-3.5" />
              Open AI Settings
            </button>
          </div>
        ) : messages.length === 0 ? (
          <div className="space-y-4">
            <div className="rounded-2xl border border-slate-200/80 bg-slate-50/70 p-4 text-xs text-slate-600 dark:border-slate-800/80 dark:bg-slate-900/50 dark:text-slate-300">
              Ask about spending trends, transactions, net worth, mortgages, bills, paystubs, or
              taxes. I compute exact figures from SQLite and navigate HomeBudget directly to the
              matching view or native chart.
            </div>

            <div>
              <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Try asking
              </div>
              <div className="space-y-2">
                {starters.map((prompt) => (
                  <button
                    key={prompt}
                    type="button"
                    disabled={busy}
                    onClick={() => void sendQuestion(prompt)}
                    className="flex w-full items-center justify-between gap-2 rounded-xl border border-slate-200/80 bg-white px-3 py-2.5 text-left text-xs text-slate-700 transition hover:border-indigo-500/40 hover:bg-indigo-500/5 dark:border-slate-800 dark:bg-slate-900/70 dark:text-slate-200 dark:hover:border-indigo-500/40"
                  >
                    <span>{prompt}</span>
                    <ArrowUpRight className="h-3.5 w-3.5 shrink-0 text-slate-400" />
                  </button>
                ))}
              </div>
            </div>
          </div>
        ) : (
          <div className="space-y-4">
            {messages.map((msg) => (
              <div
                key={msg.id}
                className={`flex flex-col ${msg.role === 'user' ? 'items-end' : 'items-start'}`}
              >
                <div
                  className={`max-w-[92%] rounded-2xl px-3.5 py-2.5 ${
                    msg.role === 'user'
                      ? 'bg-indigo-600 text-xs text-white'
                      : msg.error
                        ? 'border border-rose-500/30 bg-rose-500/10 text-xs text-rose-400'
                        : 'border border-slate-200/80 bg-slate-50 text-slate-800 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-200'
                  }`}
                >
                  {msg.role === 'user' ? (
                    <p className="whitespace-pre-wrap leading-relaxed">{msg.content}</p>
                  ) : (
                    <FormattedAnswer text={msg.content} />
                  )}
                </div>

                {/* Clickable Navigation Action Chips */}
                {msg.actions && msg.actions.length > 0 && (
                  <div className="mt-2 flex max-w-[95%] flex-wrap gap-1.5">
                    {msg.actions.map((act, idx) => {
                      const isPrimary =
                        msg.primaryAction &&
                        JSON.stringify(msg.primaryAction) === JSON.stringify(act);
                      return (
                        <button
                          key={`${msg.id}-act-${idx}`}
                          type="button"
                          onClick={() => onExecuteNavigation(act, false)}
                          className={`inline-flex items-center gap-1 rounded-xl border px-2.5 py-1 text-[11px] font-semibold transition ${
                            isPrimary
                              ? 'border-indigo-500/40 bg-indigo-500/12 text-indigo-600 hover:bg-indigo-500/20 dark:text-indigo-300'
                              : 'border-slate-200 bg-white text-slate-600 hover:border-indigo-500/40 hover:text-indigo-500 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'
                          }`}
                        >
                          <Compass className="h-3 w-3" />
                          <span>{act.label}</span>
                          <ArrowUpRight className="h-3 w-3 opacity-70" />
                        </button>
                      );
                    })}
                  </div>
                )}

                {msg.modelUsed && (
                  <div className="mt-1 px-1 font-mono text-[10px] text-slate-400">
                    {msg.modelUsed}
                  </div>
                )}
              </div>
            ))}

            {busy && (
              <div className="flex items-center gap-2 rounded-2xl border border-indigo-500/25 bg-indigo-500/8 px-3.5 py-2.5 text-xs text-indigo-600 dark:text-indigo-300">
                <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" />
                <span className="truncate">{statusText ?? 'Working...'}</span>
              </div>
            )}
            <div ref={bottomRef} />
          </div>
        )}
      </div>

      {/* Input Composer */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void sendQuestion(input);
        }}
        className="border-t border-slate-200/80 p-3 dark:border-slate-800/80"
      >
        <div className="flex items-end gap-2 rounded-2xl border border-slate-200 bg-slate-50 px-3 py-2 focus-within:border-indigo-500 dark:border-slate-800 dark:bg-slate-900">
          <textarea
            ref={inputRef}
            rows={1}
            disabled={!aiStatus?.enabled || busy}
            placeholder={
              aiStatus?.enabled
                ? 'Ask about spending, net worth, bills, taxes...'
                : 'Configure an AI provider in Settings first...'
            }
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                void sendQuestion(input);
              }
            }}
            className="max-h-28 min-h-[24px] flex-1 resize-none bg-transparent text-xs outline-none placeholder:text-slate-400 disabled:opacity-50"
          />
          {busy ? (
            <button
              type="button"
              onClick={handleStop}
              title="Stop request"
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-rose-600 text-white hover:bg-rose-500"
            >
              <Square className="h-3.5 w-3.5" />
            </button>
          ) : (
            <button
              type="submit"
              disabled={!aiStatus?.enabled || !input.trim()}
              title="Send question (Enter)"
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-indigo-600 text-white transition hover:bg-indigo-500 disabled:opacity-40"
            >
              <Send className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </form>
    </div>
  );

  return (
    <>
      {/* Desktop Docked Non-Blocking Rail (xl+) */}
      <aside className="hidden w-[390px] shrink-0 border-l border-slate-200/80 dark:border-slate-800/80 xl:block">
        <div className="sticky top-0 h-screen">{drawerInner}</div>
      </aside>

      {/* Overlay Drawer on smaller viewports (< xl) */}
      <div className="fixed inset-0 z-50 flex justify-end xl:hidden">
        <div
          className="fixed inset-0 bg-slate-950/50 backdrop-blur-xs"
          onClick={onClose}
        />
        <aside className="relative z-10 h-full w-full max-w-md border-l border-slate-200/80 shadow-2xl dark:border-slate-800/80">
          {drawerInner}
        </aside>
      </div>
    </>
  );
}
