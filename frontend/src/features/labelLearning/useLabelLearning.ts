import { useCallback, useEffect, useState } from 'react';
import { labelLearningService, type LabelLearning, type LabelMode } from '../../services/api';

/** While it learns, how often to look whether it is done. */
const POLL_MS = 2000;

export interface UseLabelLearning {
  /** Null until it was read. */
  state: LabelLearning | null;
  setMode: (mode: LabelMode) => Promise<void>;
  learn: () => Promise<void>;
}

/** What was learned from the user's labels. */
export function useLabelLearning(): UseLabelLearning {
  const [state, setState] = useState<LabelLearning | null>(null);

  const read = useCallback(async () => setState((await labelLearningService.status()).data), []);

  useEffect(() => {
    read().catch(() => undefined);
  }, [read]);

  useEffect(() => {
    if (!state?.learning) return undefined;
    // A new state sets the next timer; after a failed look the same one goes on.
    const timer = setInterval(() => void read().catch(() => undefined), POLL_MS);
    return () => clearInterval(timer);
  }, [state?.learning, read]);

  const setMode = useCallback(async (mode: LabelMode) => {
    setState((await labelLearningService.setMode(mode)).data);
  }, []);
  const learn = useCallback(async () => {
    setState((await labelLearningService.learn()).data);
  }, []);

  return { state, setMode, learn };
}
