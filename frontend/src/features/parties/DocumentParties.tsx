import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { DocumentParty, PartyRef } from '../../types/generated';
import { Button, Card, Checkbox, Dialog, IconButton, TruncatedText } from '../../ui';
import { Add, Close, Edit } from '../../ui/icons';
import { aroundHref } from '../relations/address';
import { useCatalogue, type Catalogue } from './catalogue';
import { MentionRow } from './MentionRow';
import { partyHref } from './party';
import { PartyPicker } from './PartyPicker';
import { useAct } from './useAct';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

export interface DocumentPartiesProps {
  documentId: string;
  /** Changes when the document was analysed, which may have found others. */
  version?: string | null;
}

/** The people and organisations a document concerns, and the names in it still to be settled. */
export function DocumentParties({ documentId, version }: DocumentPartiesProps) {
  const { t } = useTranslation();
  const catalogue = useCatalogue();
  const { act, busy } = useAct();
  const { data } = useLoaded(`${documentId} ${version ?? ''}`, () => partyService.ofDocument(documentId));
  const [linking, setLinking] = useState<{ party: PartyRef | null; roles: string[] } | null>(null);
  if (!data || !catalogue) return null;
  const title = t('parties.ofDocument', 'People and organisations');

  const why = (p: DocumentParty) =>
    [
      p.roles.map(catalogue.roleName).join(', '),
      p.printed_name ? t('parties.printedAs', { name: p.printed_name, defaultValue: 'printed as “{{name}}”' }) : '',
      p.origin === 'auto' && p.reason
        ? t('parties.recognisedBy', { what: p.reason, defaultValue: 'recognised by {{what}}' })
        : '',
    ]
      .filter(Boolean)
      .join(', ');

  return (
    <Card as="section" aria-label={title} className={styles.section}>
      <div className={styles.head}>
        <h3 className={styles.heading}>{title}</h3>
        <span className={styles.actions}>
          {data.parties.length + data.unsettled.length > 1 ? (
            <Link to={aroundHref({ document: documentId })} className={styles.link}>
              {t('relations.toDiagram', 'Show in the diagram')}
            </Link>
          ) : null}
          <Button size="sm" variant="ghost" icon={<Add fontSize="inherit" />} onPress={() => setLinking({ party: null, roles: [] })}>
            {t('parties.add', 'Add')}
          </Button>
        </span>
      </div>
      {data.parties.length + data.unsettled.length === 0 ? (
        <p className={styles.hint}>{t('parties.ofDocumentNone', 'Nobody linked yet')}</p>
      ) : null}
      <ul className={styles.list}>
        {data.parties.map((p) => (
          <li key={p.party.id} className={styles.row}>
            <span className={styles.rowMain}>
              <Link to={partyHref(p.party)} className={styles.link}>
                <TruncatedText>{p.party.name}</TruncatedText>
              </Link>
              {why(p) ? <span className={styles.hint}>{why(p)}</span> : null}
            </span>
            <IconButton
              size="sm"
              label={t('parties.editRoles', { name: p.party.name, defaultValue: 'Roles of {{name}}' })}
              icon={<Edit fontSize="small" />}
              onPress={() => setLinking({ party: p.party, roles: p.roles })}
            />
            <IconButton
              size="sm"
              label={t('parties.unlink', { name: p.party.name, defaultValue: 'Remove {{name}}' })}
              icon={<Close fontSize="small" />}
              isDisabled={busy}
              onPress={() => void act(() => partyService.unlink(documentId, p.party.id))}
            />
          </li>
        ))}
        {data.unsettled.map((mention) => (
          <MentionRow key={`${mention.kind} ${mention.name}`} mention={mention} catalogue={catalogue} />
        ))}
      </ul>
      {data.suggested.length > 0 ? (
        <>
          <h4 className={styles.label}>{t('parties.maybeConcerns', 'May concern')}</h4>
          <ul className={styles.list}>
            {data.suggested.map((p) => (
              <li key={p.party.id} className={styles.row}>
                <span className={styles.rowMain}>
                  <Link to={partyHref(p.party)} className={styles.link}>
                    <TruncatedText>{p.party.name}</TruncatedText>
                  </Link>
                  {why(p) ? <span className={styles.hint}>{why(p)}</span> : null}
                </span>
                <Button size="sm" isDisabled={busy} onPress={() => void act(() => partyService.link(documentId, p.party.id, p.roles))}>
                  {t('parties.link', 'Link')}
                </Button>
              </li>
            ))}
          </ul>
        </>
      ) : null}
      <Dialog isOpen={linking !== null} onOpenChange={() => setLinking(null)} title={title}>
        {linking ? (
          <LinkForm
            initial={linking}
            catalogue={catalogue}
            busy={busy}
            exclude={data.parties.map((p) => p.party.id)}
            onSave={async (id, roles) => {
              if (await act(() => partyService.link(documentId, id, roles))) setLinking(null);
            }}
          />
        ) : null}
      </Dialog>
    </Card>
  );
}

function LinkForm({
  initial,
  catalogue,
  busy,
  exclude,
  onSave,
}: {
  initial: { party: PartyRef | null; roles: string[] };
  catalogue: Catalogue;
  busy: boolean;
  exclude: readonly string[];
  onSave: (id: string, roles: string[]) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [party, setParty] = useState(initial.party);
  const [roles, setRoles] = useState(initial.roles);
  if (!party) {
    return <PartyPicker label={t('parties.find', 'Find a record')} exclude={exclude} canCreate onPick={setParty} />;
  }
  return (
    <div className={styles.form}>
      <span className={`${styles.value} ${styles.strong}`}>{party.name}</span>
      <div role="group" aria-label={t('parties.roles', 'Role in the document')} className={styles.roles}>
        {catalogue.roles.map((role) => (
          <Checkbox
            key={role.key}
            label={catalogue.say(role)}
            isSelected={roles.includes(role.key)}
            onChange={(on) => setRoles((r) => (on ? [...r, role.key] : r.filter((k) => k !== role.key)))}
          />
        ))}
      </div>
      <span className={styles.actions}>
        <Button variant="primary" isPending={busy} onPress={() => void onSave(party.id, roles)}>
          {t('common.actions.save')}
        </Button>
      </span>
    </div>
  );
}
