import type { OverviewTimeframe, PageKey, UiNavigationAction } from './navigation';

export type AiProviderKind = 'disabled' | 'gemini' | 'openai_compatible';

export interface AiStatus {
  enabled: boolean;
  provider: AiProviderKind;
  mode: string;
  source: string;
  analysis_model: string | null;
  fast_model: string | null;
  available_count: number;
  available_models?: string[];
  openai_base_url?: string | null;
  openai_model?: string | null;
  openai_has_api_key?: boolean;
  gemini_configured?: boolean;
}

export interface UpdateAiConfigPayload {
  provider?: AiProviderKind;
  api_key?: string;
  openai_base_url?: string;
  openai_api_key?: string;
  openai_model?: string;
}

export interface AiChatHistoryItem {
  role: 'user' | 'assistant';
  content: string;
}

export interface UiContextSnapshot {
  active_page: PageKey;
  overview?: {
    timeframe: OverviewTimeframe;
    month: string;
    ytd_year: number;
    custom_start: string;
    custom_end: string;
    chart_mode: 'cashflow' | 'networth';
  };
  transactions_filter?: {
    search?: string;
    merchant?: string;
    account_id?: string;
    category_id?: string;
    month?: string;
    from_date?: string;
    to_date?: string;
    direction?: string;
  };
  bills_month?: string;
  paystubs_year?: number;
}

export interface AiChatResponse {
  answer: string;
  primary_action: UiNavigationAction | null;
  actions: UiNavigationAction[];
  tools_used: string[];
  model_used: string;
  provider: AiProviderKind;
}

export type AiStreamEvent =
  | { type: 'status'; text: string }
  | { type: 'navigate'; action: UiNavigationAction; primary: boolean }
  | {
      type: 'answer';
      answer: string;
      primary_action: UiNavigationAction | null;
      actions: UiNavigationAction[];
      tools_used: string[];
      model_used: string;
      provider: AiProviderKind;
    }
  | { type: 'error'; message: string };

export interface MonthlyAiInsights {
  month: string;
  timeframe?: OverviewTimeframe;
  timeframe_label?: string;
  model_used: string;
  headline: string;
  highlights: string[];
  watchouts: string[];
  actionable_tips: string[];
}

export interface CategorySuggestion {
  merchant: string;
  suggested_category: string;
  suggested_pattern: string;
  reasoning: string;
}
