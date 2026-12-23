import { useCallback, useEffect, useRef, useState } from 'react';
import { knowledgeService } from '../../../services/api';
import type { DocumentKnowledge } from '../../../types/generated';

/** How often the overview is re-read while an analysis is waiting or running. */
export const ANALYSIS_POLL_MS = 4_000;

const isRunning = (k: DocumentKnowledge | null) =>
  k?.profile.analysis_status === 'pending' || k?.profile.analysis_status === 'processing';

export interface UseKnowledgeResult {
  knowledge: DocumentKnowledge | null;
  failed: boolean;
  /** True while an analysis is waiting or running. */
  isAnalyzing: boolean;
  refresh: () => Promise<void>;
  setKnowledge: (next: DocumentKnowledge) => void;
}

/**
 * What is known about one document. Follows a running analysis, and calls `onAnalyzed` when it
 * ends, as it may have added labels or a name.
 */
export function useKnowledge(documentId: string, onAnalyzed: () => void): UseKnowledgeResult {
  const [knowledge, setKnowledge] = useState<DocumentKnowledge | null>(null);
  const [failed, setFailed] = useState(false);
  const analyzed = useRef(onAnalyzed);
  analyzed.current = onAnalyzed;
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  const refresh = useCallback(async () => {
    try {
      const res = await knowledgeService.get(documentId);
      if (!live.current) return;
      setKnowledge(res.data);
      setFailed(false);
    } catch {
      if (live.current) setFailed(true);
    }
  }, [documentId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const running = isRunning(knowledge);
  useEffect(() => {
    if (!running) return undefined;
    const timer = window.setInterval(() => void refresh(), ANALYSIS_POLL_MS);
    return () => {
      window.clearInterval(timer);
      if (live.current) analyzed.current();
    };
  }, [running, refresh]);

  return { knowledge, failed, isAnalyzing: running, refresh, setKnowledge };
}
