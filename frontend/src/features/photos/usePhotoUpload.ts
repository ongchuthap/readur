import { useCallback, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { holdPage } from '../../lib/holdPage';
import { apiErrorMessage, documentService } from '../../services/api';
import { useToast } from '../../ui';
import { notifyPhotosChanged } from './events';

const AT_ONCE = 3;

/** Adds photos to the library: a few at a time, going on past those that fail. */
export function usePhotoUpload(): { add: (files: File[]) => void; progress: { done: number; total: number } | null } {
  const { t } = useTranslation();
  const toast = useToast();
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const queue = useRef<File[]>([]);
  const running = useRef(false);

  const run = useCallback(async () => {
    running.current = true;
    const release = holdPage();
    let added = 0;
    const failed: string[] = [];
    let reason: string | null = null;
    const work = async () => {
      for (let file = queue.current.shift(); file; file = queue.current.shift()) {
        try {
          await documentService.upload(file);
          added += 1;
        } catch (err) {
          failed.push(file.name);
          reason ??= apiErrorMessage(err);
        }
        setProgress((p) => p && { ...p, done: p.done + 1 });
      }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, work));
    running.current = false;
    release();
    setProgress(null);
    notifyPhotosChanged();
    if (added > 0) {
      toast.show({ title: t('photos.added', { count: added, defaultValue: '{{count}} photos added', defaultValue_one: '1 photo added' }), tone: 'success' });
    }
    if (failed.length > 0) {
      toast.show({
        title: t('photos.addFailed', { count: failed.length, defaultValue: '{{count}} photos could not be added', defaultValue_one: '1 photo could not be added' }),
        description: [failed.slice(0, 3).join(', '), reason].filter(Boolean).join(': '),
        tone: 'danger',
      });
    }
  }, [t, toast]);

  const add = useCallback(
    (files: File[]) => {
      if (files.length === 0) return;
      queue.current.push(...files);
      setProgress((p) => ({ done: p?.done ?? 0, total: (p?.total ?? 0) + files.length }));
      if (!running.current) void run();
    },
    [run],
  );
  return { add, progress };
}
