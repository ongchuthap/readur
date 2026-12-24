import { useCallback, useEffect, useState } from 'react';
import { likenessService, type SimilarDocuments } from '../../services/api';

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
    likenessService
      .similar(documentId)
      .then((res) => {
        if (!cancelled) setFound(res.data);
      })
      .catch(() => {
        if (!cancelled) setFound(null);
      });
    return () => {
      cancelled = true;
    };
  }, [documentId, version, attempt]);

  return { found, reload: useCallback(() => setAttempt((n) => n + 1), []) };
}
