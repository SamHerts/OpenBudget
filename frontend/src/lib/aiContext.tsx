import { createContext, useContext } from 'react';
import type { AiStatus } from './types';

export interface AiStatusContextValue {
  aiStatus: AiStatus | null;
  setAiStatus: (status: AiStatus | null) => void;
  refreshAiStatus: () => Promise<void>;
}

export const AiStatusContext = createContext<AiStatusContextValue>({
  aiStatus: null,
  setAiStatus: () => {},
  refreshAiStatus: async () => {},
});

export function useAiStatus(): AiStatusContextValue {
  return useContext(AiStatusContext);
}
