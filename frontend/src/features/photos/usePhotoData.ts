import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, faceService, photoService } from '../../services/api';
import type { FaceGroup, PhotoStatus } from '../../types/generated';
import { useToast } from '../../ui';
import { notifyPhotosChanged, useOnPhotosChanged } from './events';

/** What `load` answers, loaded again when `key` or any photo changes. Null until it is there. */
export function usePhotoData<T>(key: string, load: () => Promise<{ data: T }>): { data: T | null; failed: boolean; reload: () => void } {
  const [state, setState] = useState<{ key: string; data: T | null; failed: boolean }>({ key, data: null, failed: false });
  const latest = useRef(load);
  latest.current = load;
  const turn = useRef(0);
  const reload = useCallback(() => {
    const mine = ++turn.current;
    latest
      .current()
      .then(({ data }) => mine === turn.current && setState({ key, data, failed: false }))
      .catch(() => mine === turn.current && setState((s) => ({ key, data: s.key === key ? s.data : null, failed: true })));
  }, [key]);
  useEffect(() => {
    reload();
    return () => {
      turn.current += 1;
    };
  }, [reload]);
  useOnPhotosChanged(reload);
  return state.key === key ? { data: state.data, failed: state.failed, reload } : { data: null, failed: false, reload };
}

/** The most named people the server gives at once. */
const PEOPLE = 500;

/** The people in photos who have a name. */
export const useNamedPeople = (): FaceGroup[] | null =>
  usePhotoData('named', () => faceService.groups({ named: true, limit: PEOPLE })).data?.groups ?? null;

/** The face shown for each person who has a name in photos, by the person's id. */
export function useFaces(): ReadonlyMap<string, string> {
  const named = useNamedPeople();
  return useMemo(() => new Map((named ?? []).flatMap((g) => (g.person && g.cover_face_id ? [[g.person.id, g.cover_face_id]] : []))), [named]);
}

const POLL_MS = 4000;

/** How many photos there are. While new ones are being read, looks again and refreshes the lists. */
export function usePhotoStatus(): PhotoStatus | null {
  const { data, reload } = usePhotoData('status', () => photoService.status());
  const unread = data ? data.waiting + (data.faces_installed && data.faces_enabled ? data.faces_waiting : 0) : 0;
  const before = useRef(unread);
  useEffect(() => {
    if (unread < before.current) notifyPhotosChanged();
    before.current = unread;
    if (unread === 0) return undefined;
    const timer = setInterval(reload, POLL_MS);
    return () => clearInterval(timer);
  }, [unread, reload]);
  return data;
}

/**
 * Runs one change at a time, refreshes every list, and says why it failed. Calls during a change are
 * ignored, so what was pressed need not be disabled, which would take the focus from it.
 */
export function usePhotoChange() {
  const { t } = useTranslation();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const run = useCallback(
    async (change: () => Promise<unknown>, done?: string): Promise<boolean> => {
      if (running.current) return false;
      running.current = true;
      setBusy(true);
      try {
        await change();
        notifyPhotosChanged();
        if (done) toast.show({ title: done, tone: 'success' });
        return true;
      } catch (err) {
        toast.show({
          title: t('photos.changeFailed', 'Could not save the change'),
          description: apiErrorMessage(err) ?? undefined,
          tone: 'danger',
        });
        return false;
      } finally {
        running.current = false;
        setBusy(false);
      }
    },
    [t, toast],
  );
  return { run, busy };
}
