import { useEffect, useState } from 'react';
import { documentService, queueService } from '../../services/api';

export interface IntakeSummary {
  attention: number | null;
  processing: number | null;
}

const settle = async <T,>(p: Promise<T>): Promise<T | null> => {
  try {
    return await p;
  } catch {
    return null;
  }
};

/** Counts for the page header; each one is independent, so a failing request just hides its part. */
export function useIntakeSummary(refreshKey: unknown): IntakeSummary {
  const [summary, setSummary] = useState<IntakeSummary>({ attention: null, processing: null });

  useEffect(() => {
    let alive = true;
    void Promise.all([
      settle(documentService.getFailedOcrDocuments(1, 0)),
      settle(queueService.getStats()),
    ]).then(([failed, stats]) => {
      if (!alive) return;
      setSummary({
        attention:
          failed?.data?.pagination?.total ?? failed?.data?.statistics?.total_failed ?? null,
        processing: stats?.data ? (stats.data.pending_count ?? 0) + (stats.data.processing_count ?? 0) : null,
      });
    });
    return () => {
      alive = false;
    };
  }, [refreshKey]);

  return summary;
}
