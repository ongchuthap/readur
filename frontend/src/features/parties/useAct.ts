import { useCallback, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage } from '../../services/api';
import { useToast } from '../../ui';
import { notifyPartiesChanged } from './events';

/** Runs one change at a time, tells every list about it, and shows why it failed. */
export function useAct() {
  const { t } = useTranslation();
  const toast = useToast();
  const [busy, setBusy] = useState(false);

  const act = useCallback(
    async (change: () => Promise<unknown>): Promise<boolean> => {
      setBusy(true);
      try {
        await change();
        notifyPartiesChanged();
        return true;
      } catch (err) {
        toast.show({
          title: t('parties.saveFailed', 'Could not save the change'),
          description: apiErrorMessage(err) ?? undefined,
          tone: 'danger',
        });
        return false;
      } finally {
        setBusy(false);
      }
    },
    [t, toast],
  );

  return { act, busy };
}
