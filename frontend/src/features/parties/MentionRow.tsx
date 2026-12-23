import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { Mention, SettleMention } from '../../types/generated';
import { Button, Dialog } from '../../ui';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import type { Catalogue } from './catalogue';
import { PartyPicker } from './PartyPicker';
import { useAct } from './useAct';
import styles from './Parties.module.css';

export interface MentionRowProps {
  mention: Mention;
  catalogue: Catalogue;
  /** Lists the documents the name was found in. */
  showDocuments?: boolean;
}

/** A name found in documents, and what it can stand for. The answer holds for later documents. */
export function MentionRow({ mention, catalogue, showDocuments = false }: MentionRowProps) {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const drawer = useDocumentDrawer();
  const [picking, setPicking] = useState(false);
  const { kind, name, candidates, documents } = mention;
  const settle = (decision: Pick<SettleMention, 'action' | 'party_id'>) => {
    setPicking(false);
    void act(() => partyService.settle({ kind, name, ...decision }));
  };
  const about = [...mention.roles.map(catalogue.roleName), ...mention.numbers].join(' · ');
  const more = mention.document_count - documents.length;

  return (
    <li className={`${styles.row} ${styles.wrapRow}`}>
      <span className={styles.rowMain}>
        <span className={`${styles.value} ${styles.strong}`}>{name}</span>
        {about ? <span className={styles.hint}>{about}</span> : null}
        {showDocuments ? (
          <span className={styles.hint}>
            {documents.map((doc, i) => (
              <span key={doc.id}>
                {i > 0 ? ', ' : ''}
                <Link to={drawer.href(doc.id)} state={drawer.linkState} className={styles.link}>
                  {doc.name}
                </Link>
              </span>
            ))}
            {more > 0 ? ` ${t('parties.andMore', { count: more, defaultValue: 'and {{count}} more' })}` : ''}
          </span>
        ) : null}
      </span>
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
      </span>
      <Dialog isOpen={picking} onOpenChange={setPicking} title={t('parties.whoIs', { name, defaultValue: 'Who is “{{name}}”?' })}>
        <PartyPicker
          label={t('parties.find', 'Find a record')}
          kind={kind}
          onPick={(party) => settle({ action: 'link', party_id: party.id })}
        />
      </Dialog>
    </li>
  );
}
