import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { PartyKind, PartyRef, SettleMention } from '../../types/generated';
import { Button, Dialog } from '../../ui';
import { PartyPicker } from './PartyPicker';
import { useAct } from './useAct';
import styles from './Parties.module.css';

export interface AnswersProps {
  kind: PartyKind;
  name: string;
  /** Records it could be. */
  candidates?: readonly PartyRef[];
}

/** Whom a name without a record stands for: one of the records, a new one, or nobody. */
export function Answers({ kind, name, candidates = [] }: AnswersProps) {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const [picking, setPicking] = useState(false);
  const settle = (decision: Pick<SettleMention, 'action' | 'party_id'>) => {
    setPicking(false);
    void act(() => partyService.settle({ kind, name, ...decision }));
  };
  return (
    <span className={styles.actions}>
      {candidates.map((party) => (
        <Button key={party.id} size="sm" isDisabled={busy} onPress={() => settle({ action: 'link', party_id: party.id })}>
          {t('parties.itIs', { name: party.name, defaultValue: 'It is {{name}}' })}
        </Button>
      ))}
      <Button size="sm" isDisabled={busy} onPress={() => settle({ action: 'create' })}>
        {t('parties.newRecord', 'New record')}
      </Button>
      <Button size="sm" variant="ghost" isDisabled={busy} onPress={() => setPicking(true)}>
        {t('parties.choose', 'Choose…')}
      </Button>
      <Button size="sm" variant="ghost" isDisabled={busy} onPress={() => settle({ action: 'ignore' })}>
        {t('parties.ignore', 'Ignore')}
      </Button>
      <Dialog isOpen={picking} onOpenChange={setPicking} title={t('parties.whoIs', { name, defaultValue: 'Who is “{{name}}”?' })}>
        <PartyPicker label={t('parties.find', 'Find a record')} kind={kind} onPick={(party) => settle({ action: 'link', party_id: party.id })} />
      </Dialog>
    </span>
  );
}
