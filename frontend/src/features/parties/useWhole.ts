import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, partyService } from '../../services/api';
import type { PartyFact } from '../../types/generated';
import { useToast } from '../../ui';

/** Reads a masked fact in full; says so when that fails. */
export function useWhole(recordId: string) {
  const { t } = useTranslation();
  const toast = useToast();
  return useCallback(
    async (fact: PartyFact): Promise<PartyFact | undefined> => {
      if (!fact.masked) return fact;
      try {
        const { data } = await partyService.get(recordId, true);
        return data.facts.find((f) => f.id === fact.id);
      } catch (err) {
        toast.show({
          title: t('parties.loadFailed', 'Could not load'),
          description: apiErrorMessage(err) ?? undefined,
          tone: 'danger',
        });
        return undefined;
      }
    },
    [recordId, t, toast],
  );
}
