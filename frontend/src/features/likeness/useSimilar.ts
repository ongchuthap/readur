import { useCallback, useEffect, useState } from 'react';
import { likenessService, type SimilarDocuments } from '../../services/api';

/** A new document is compared some seconds after its text was read. */
const ASK_AGAIN_MS = 5000;
const TIMES = 12;

export interface UseSimilar {
  /** Null until they were read, or when they could not be. */
  found: SimilarDocuments | null;
  reload: () => void;
}

/** What is like a document; read again when `version` changes. */
export function useSimilar(documentId: string, version: string): UseSimilar {
  const [found, setFound] = useState<SimilarDocuments | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ask = (times: number) => {
      likenessService
        .similar(documentId)
        .then((res) => {
          if (cancelled) return;
          setFound(res.data);
          if (!res.data.ready && times > 1) timer = setTimeout(() => ask(times - 1), ASK_AGAIN_MS);
        })
        .catch(() => {
          if (!cancelled) setFound(null);
        });
    };
    ask(TIMES);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [documentId, version, attempt]);

  return { found, reload: useCallback(() => setAttempt((n) => n + 1), []) };
}
