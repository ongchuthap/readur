import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { trashService } from '../../services/api/trash';
import { useToast, type ToastTone } from '../../ui';
import { GROUPS_CHANGED_EVENT } from '../groups/useGroups';
import { LABELS_CHANGED_EVENT } from '../labels';
import { PHOTOS_CHANGED_EVENT } from '../photos/events';
import { DOCUMENTS_CHANGED_EVENT, DOCUMENTS_RESTORED_EVENT } from '../shell/documentEvents';

const CHANGED_EVENT = 'readur:trash-changed';

/** An Undo that goes away while it is being read helps nobody. */
const UNDO_TIMEOUT_MS = 10_000;

const announce = (event: string) => window.dispatchEvent(new CustomEvent(event));

export function notifyTrashChanged(): void {
  announce(CHANGED_EVENT);
}

/** Everything that lists or counts documents reads them again. */
export function notifyRestored(): void {
  [
    CHANGED_EVENT,
    DOCUMENTS_RESTORED_EVENT,
    DOCUMENTS_CHANGED_EVENT,
    GROUPS_CHANGED_EVENT,
    LABELS_CHANGED_EVENT,
    PHOTOS_CHANGED_EVENT,
  ].forEach(announce);
}

export interface TrashSummary {
  count: number;
  /** Days a deleted document stays; 0 when the server deletes for good at once. */
  keepDays: number;
}

/** How much is in the trash and for how long, kept fresh. Null until loaded. */
export function useTrashSummary(): TrashSummary | null {
  const [summary, setSummary] = useState<TrashSummary | null>(null);
  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      try {
        const { data } = await trashService.list({ limit: 1 });
        if (!cancelled && typeof data?.total === 'number') {
          setSummary({ count: data.total, keepDays: data.keep_days });
        }
      } catch {
        /* keep what we had */
      }
    };
    void load();
    const onChanged = () => void load();
    const events = [CHANGED_EVENT, DOCUMENTS_CHANGED_EVENT];
    events.forEach((event) => window.addEventListener(event, onChanged));
    return () => {
      cancelled = true;
      events.forEach((event) => window.removeEventListener(event, onChanged));
    };
  }, []);
  return summary;
}

/** Brings documents back and says how it went; resolves to whether any came back. */
export function useRestore(): (ids: string[]) => Promise<boolean> {
  const { t } = useTranslation();
  const toast = useToast();
  return useCallback(
    async (ids: string[]) => {
      try {
        const { data } = await trashService.restore(ids);
        const count = data.restored.length;
        if (count > 0) {
          notifyRestored();
          toast.show({
            title: t('trash.restored', { count, defaultValue: '{{count}} documents restored', defaultValue_one: '1 document restored' }),
            tone: 'success',
          });
        }
        if (data.failed.length > 0) {
          const duplicates = data.failed.filter((f) => f.existing_document_id).length;
          toast.show({
            title: t('trash.notRestored', {
              count: data.failed.length,
              defaultValue: '{{count}} documents not restored',
              defaultValue_one: '1 document not restored',
            }),
            description: duplicates > 0 ? t('trash.duplicate', 'The same file is already in your documents.') : undefined,
            tone: 'danger',
          });
        }
        return count > 0;
      } catch {
        toast.show({ title: t('trash.restoreFailed', 'Could not restore from the trash'), tone: 'danger' });
        return false;
      }
    },
    [t, toast],
  );
}

/** Says that documents were deleted, with an Undo when they are in the trash. */
export function useDeletedToast(): (options: { title: string; tone?: ToastTone; ids: string[]; inTrash: boolean }) => void {
  const { t } = useTranslation();
  const toast = useToast();
  const restore = useRestore();
  return useCallback(
    ({ title, tone = 'success', ids, inTrash }) => {
      notifyTrashChanged();
      if (!inTrash || ids.length === 0) {
        toast.show({ title, tone });
        return;
      }
      toast.show({
        title,
        tone,
        description: t('trash.moved', 'Moved to the trash'),
        action: { label: t('trash.undo', 'Undo'), onPress: () => void restore(ids) },
        timeout: UNDO_TIMEOUT_MS,
      });
    },
    [t, toast, restore],
  );
}
