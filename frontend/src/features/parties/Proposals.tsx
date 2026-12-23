import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { PartyFact } from '../../types/generated';
import { Button, IconButton } from '../../ui';
import { Check, Close } from '../../ui/icons';
import type { Catalogue } from './catalogue';
import { FactRow } from './FactRow';
import { useAct } from './useAct';
import styles from './Parties.module.css';

/** Facts analysis found about one record, to record or reject. */
export function Proposals({ facts, catalogue }: { facts: readonly PartyFact[]; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const decide = (ids: string[], accept: boolean) => void act(() => partyService.decide(ids, accept));
  const all = facts.map((f) => f.id);
  return (
    <>
      <ul className={styles.list}>
        {facts.map((fact) => {
          const name = catalogue.fieldName(fact.party.kind, fact.field, fact.label);
          return (
            <FactRow
              key={fact.id}
              fact={fact}
              catalogue={catalogue}
              actions={
                <>
                  <IconButton
                    size="sm"
                    label={t('parties.accept', { name, defaultValue: 'Record {{name}}' })}
                    icon={<Check fontSize="small" />}
                    isDisabled={busy}
                    onPress={() => decide([fact.id], true)}
                  />
                  <IconButton
                    size="sm"
                    label={t('parties.reject', { name, defaultValue: 'Reject {{name}}' })}
                    icon={<Close fontSize="small" />}
                    isDisabled={busy}
                    onPress={() => decide([fact.id], false)}
                  />
                </>
              }
            />
          );
        })}
      </ul>
      {facts.length > 1 ? (
        <span className={styles.actions}>
          <Button size="sm" isDisabled={busy} onPress={() => decide(all, true)}>
            {t('parties.acceptAll', 'Record all')}
          </Button>
          <Button size="sm" variant="ghost" isDisabled={busy} onPress={() => decide(all, false)}>
            {t('parties.rejectAll', 'Reject all')}
          </Button>
        </span>
      ) : null}
    </>
  );
}
