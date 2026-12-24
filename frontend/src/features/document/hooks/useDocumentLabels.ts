import { useCallback, useEffect, useRef, useState } from 'react';
import { labelService } from '../../../services/api';
import { notifyLabelsChanged, type LabelData } from '../../labels';

export type NewLabel = Omit<
  LabelData,
  'id' | 'created_at' | 'updated_at' | 'document_count' | 'source_count'
>;

export interface LabelSaveResult {
  ok: boolean;
  /** After a failure: the labels now shown, with the failed change taken back. */
  restored: LabelData[] | null;
}

export interface UseDocumentLabelsResult {
  labels: LabelData[];
  available: LabelData[];
  /** True until the labels were read once. */
  isLoading: boolean;
  /** The labels could not be read, so nothing is known that could be edited. */
  failed: boolean;
  /**
   * Shows `next` at once and saves what differs from the labels on screen: labels something else
   * gave the document meanwhile (an analysis, another window) stay. A failed save takes back
   * only its own change, so it cannot undo a newer one.
   */
  save: (next: LabelData[]) => Promise<LabelSaveResult>;
  create: (label: NewLabel) => Promise<LabelData>;
  /** Re-reads the labels, when something other than this drawer changed them. */
  reload: () => void;
}

interface Change {
  mode: 'add' | 'remove';
  labels: LabelData[];
}

const missingFrom = (labels: LabelData[], others: LabelData[]) =>
  labels.filter((label) => !others.some((other) => other.id === label.id));

function changesBetween(before: LabelData[], after: LabelData[]): Change[] {
  const changes: Change[] = [
    { mode: 'add', labels: missingFrom(after, before) },
    { mode: 'remove', labels: missingFrom(before, after) },
  ];
  return changes.filter((change) => change.labels.length > 0);
}

/** `labels` as they were before `changes`. */
function takenBack(labels: LabelData[], changes: Change[]): LabelData[] {
  return changes.reduce(
    (now, change) =>
      change.mode === 'add'
        ? missingFrom(now, change.labels)
        : [...now, ...missingFrom(change.labels, now)],
    labels,
  );
}

/** Labels on one document plus the user's label catalogue. */
export function useDocumentLabels(documentId: string | undefined): UseDocumentLabelsResult {
  const [labels, setLabels] = useState<LabelData[]>([]);
  const [available, setAvailable] = useState<LabelData[]>([]);
  const [status, setStatus] = useState<'loading' | 'ready' | 'failed'>('loading');
  const [attempt, setAttempt] = useState(0);
  // What is on screen, for telling what a save changes even before the next render.
  const shown = useRef<LabelData[]>([]);
  const saves = useRef({ started: 0, running: 0, reloadAfter: false });

  const show = useCallback((next: LabelData[]) => {
    shown.current = next;
    setLabels(next);
  }, []);

  const reload = useCallback(() => {
    setStatus((now) => (now === 'failed' ? 'loading' : now));
    setAttempt((n) => n + 1);
  }, []);

  useEffect(() => {
    if (!documentId) return undefined;
    let cancelled = false;
    const startedBefore = saves.current.started;
    const savingAlready = saves.current.running > 0;
    Promise.all([labelService.getDocumentLabels(documentId), labelService.list(false)])
      .then(([mine, all]) => {
        if (cancelled) return;
        setAvailable(all.data as LabelData[]);
        setStatus('ready');
        // Read around a save, the answer may lack that change: ask again once it is stored.
        if (savingAlready || saves.current.started !== startedBefore) {
          if (saves.current.running > 0) saves.current.reloadAfter = true;
          else reload();
          return;
        }
        show(mine.data as LabelData[]);
      })
      .catch(() => {
        // A failed re-read keeps the labels already known.
        if (!cancelled) setStatus((now) => (now === 'loading' ? 'failed' : now));
      });
    return () => {
      cancelled = true;
    };
  }, [documentId, attempt, reload, show]);

  const save = useCallback(
    async (next: LabelData[]): Promise<LabelSaveResult> => {
      if (!documentId) return { ok: false, restored: null };
      const open = changesBetween(shown.current, next);
      saves.current.started += 1;
      saves.current.running += 1;
      show(next);
      try {
        while (open.length > 0) {
          const { labels: changed, mode } = open[0];
          await labelService.bulkAssign([documentId], changed.map((l) => l.id), mode);
          open.shift();
        }
        notifyLabelsChanged();
        return { ok: true, restored: null };
      } catch {
        show(takenBack(shown.current, open));
        return { ok: false, restored: shown.current };
      } finally {
        saves.current.running -= 1;
        if (saves.current.running === 0 && saves.current.reloadAfter) {
          saves.current.reloadAfter = false;
          reload();
        }
      }
    },
    [documentId, reload, show],
  );

  const create = useCallback(async (label: NewLabel) => {
    const res = await labelService.create(label);
    const created = res.data as LabelData;
    setAvailable((prev) => [...prev, created]);
    return created;
  }, []);

  return {
    labels,
    available,
    isLoading: status === 'loading',
    failed: status === 'failed',
    save,
    create,
    reload,
  };
}
