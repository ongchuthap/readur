import { useEffect, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService, relationService } from '../../services/api';
import type { EvidenceDocument, EvidenceFact, NetworkParty } from '../../types/generated';
import { Button, Skeleton, TruncatedText } from '../../ui';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { Answers } from '../parties/Answers';
import type { Catalogue } from '../parties/catalogue';
import { LoadFailed } from '../parties/LoadFailed';
import { capacity, usePartyLink } from '../parties/party';
import { useAct } from '../parties/useAct';
import { useLoaded } from '../parties/useLoaded';
import type { Words } from './words';
import styles from './Relations.module.css';

const PAGE = 6;

export interface EvidencePanelProps {
  a: string;
  /** Whom the panel is about. */
  b: string;
  catalogue: Catalogue;
  words: Words;
  /** Others `b` is linked with in the picture. */
  others?: readonly { party: NetworkParty; line: string }[];
  /** Looks into the link between `b` and one of those. */
  onOther?: (id: string) => void;
  /** Back to the link with the one in the middle. */
  onBack?: () => void;
  /** Puts `b` in the middle. */
  onCenter?: () => void;
}

/** Why two are linked: what is recorded, with the words it was read from, and the documents both are in. */
export function EvidencePanel({ a, b, catalogue, words, others = [], onOther, onBack, onCenter }: EvidencePanelProps) {
  const { t } = useTranslation();
  const [reveal, setReveal] = useState(false);
  const key = `${a} ${b} ${reveal}`;
  const { data, failed, reload } = useLoaded(key, () => relationService.evidence(a, b, { limit: PAGE, reveal }));
  const [more, setMore] = useState<EvidenceDocument[]>([]);
  useEffect(() => setMore([]), [data]);
  const partyLink = usePartyLink();

  if (!data) {
    return failed ? <LoadFailed onRetry={reload} /> : <Skeleton lines={6} label={t('shell.loading', 'Loading')} />;
  }
  const names = new Map([data.a, data.b].map((p) => [p.id, p]));
  const documents = [...data.documents, ...more];
  const showMore = () =>
    relationService
      .evidence(a, b, { limit: PAGE, offset: documents.length, reveal })
      .then((res) => setMore((m) => [...m, ...res.data.documents]))
      .catch(reload);

  return (
    <div className={styles.panel}>
      <div className={styles.panelHead}>
        <h2 className={styles.panelTitle}>{data.b.name}</h2>
        <p className={styles.hint}>
          {t('relations.and', { name: data.a.name, defaultValue: 'and {{name}}' })}
          {data.shared.last
            ? `, ${t('relations.lastSeen', { date: words.day(data.shared.last), defaultValue: 'last together on {{date}}' })}`
            : ''}
        </p>
        <div className={styles.actions}>
          {onCenter ? (
            <Button size="sm" onPress={onCenter}>
              {t('relations.center', 'Put in the middle')}
            </Button>
          ) : null}
          {data.b.tentative ? (
            <Unconfirmed party={data.b} />
          ) : (
            <Link className={styles.link} {...partyLink(data.b.id)}>
              {t('relations.openRecord', 'Open record')}
            </Link>
          )}
          {onBack ? (
            <Button size="sm" variant="ghost" onPress={onBack}>
              {t('relations.back', 'Back')}
            </Button>
          ) : null}
        </div>
      </div>

      {data.facts.length > 0 ? (
        <Part title={t('relations.onRecord', 'What is recorded')}>
          <ul className={styles.facts}>
            {data.facts.map((fact) => (
              <Fact key={fact.fact_id} fact={fact} other={names.get(fact.related)} catalogue={catalogue} words={words} />
            ))}
          </ul>
        </Part>
      ) : null}
      {data.secret > 0 ? (
        <p className={styles.hint}>
          {t('relations.secret', { count: data.secret, defaultValue: '{{count}} private relations are not shown', defaultValue_one: '1 private relation is not shown' })}{' '}
          <Button size="sm" variant="ghost" onPress={() => setReveal(true)}>
            {t('relations.reveal', 'Show')}
          </Button>
        </p>
      ) : null}

      {documents.length > 0 ? (
        <Part title={t('relations.bothIn', { count: data.document_total, defaultValue: 'Both are in {{count}} documents', defaultValue_one: 'Both are in 1 document' })}>
          <ul className={styles.papers}>
            {documents.map((doc) => (
              <Paper key={doc.id} doc={doc} catalogue={catalogue} words={words} names={[data.a.name, data.b.name]} />
            ))}
          </ul>
          {documents.length < data.document_total ? (
            <Button size="sm" variant="ghost" onPress={() => void showMore()}>
              {t('parties.showMore', 'Show more')}
            </Button>
          ) : null}
        </Part>
      ) : null}

      {others.length > 0 && onOther ? (
        <Part title={t('relations.others', 'Also linked with')}>
          <ul className={styles.others}>
            {others.map(({ party, line }) => (
              <li key={party.id}>
                <Button variant="ghost" className={styles.other} onPress={() => onOther(party.id)}>
                  <span className={styles.otherName}>{party.name}</span>
                  <span className={styles.hint}>{line}</span>
                </Button>
              </li>
            ))}
          </ul>
        </Part>
      ) : null}
    </div>
  );
}

/** A name found in documents that nobody confirmed, and the answers to it. */
export function Unconfirmed({ party }: { party: NetworkParty }) {
  const { t } = useTranslation();
  return (
    <>
      <p className={styles.hint}>{t('relations.whoIsIt', 'A name found in documents. Who it is has not been confirmed.')}</p>
      <Answers kind={party.kind} name={party.name} />
    </>
  );
}

export function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles.part}>
      <h3 className={styles.partTitle}>{title}</h3>
      {children}
    </section>
  );
}

interface FactProps {
  fact: EvidenceFact;
  other?: NetworkParty;
  catalogue: Catalogue;
  words: Words;
}

function Fact({ fact, other, catalogue, words }: FactProps) {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const drawer = useDocumentDrawer();
  const name = other?.name ?? '';
  const isProposed = fact.kind === 'proposed';
  const says = [name, fact.note ? capacity(fact.note, { name }) : '', words.when(fact)].filter(Boolean).join(', ');
  return (
    <li className={styles.fact}>
      <span className={styles.factLabel}>
        {catalogue.say(fact.label)}
        {isProposed ? `, ${t('relations.suggested', 'suggested')}` : ''}
      </span>
      <span>{says}</span>
      {fact.quote ? <blockquote className={styles.quote}>{fact.quote}</blockquote> : null}
      {fact.document ? (
        <Link className={styles.link} to={drawer.href(fact.document.id)} state={drawer.linkState}>
          <TruncatedText>{fact.document.name}</TruncatedText>
        </Link>
      ) : null}
      {isProposed ? (
        <span className={styles.actions}>
          <Button size="sm" isDisabled={busy} onPress={() => void act(() => partyService.decide([fact.fact_id], true))}>
            {t('relations.right', 'That is right')}
          </Button>
          <Button size="sm" variant="ghost" isDisabled={busy} onPress={() => void act(() => partyService.decide([fact.fact_id], false))}>
            {t('relations.wrong', 'Not right')}
          </Button>
        </span>
      ) : null}
    </li>
  );
}

function Paper({ doc, catalogue, words, names }: { doc: EvidenceDocument; catalogue: Catalogue; words: Words; names: [string, string] }) {
  const { t } = useTranslation();
  const drawer = useDocumentDrawer();
  const roles = [doc.a_roles, doc.b_roles].flatMap((of, i) => (of.length ? [`${names[i]}: ${of.map(catalogue.roleName).join(', ')}`] : []));
  const about = [doc.date ? words.day(doc.date) : null, doc.is_photo ? t('relations.photo', 'photo') : null].filter(Boolean);
  return (
    <li className={styles.paper}>
      <Link className={styles.link} to={drawer.href(doc.id)} state={drawer.linkState}>
        <TruncatedText>{doc.name}</TruncatedText>
      </Link>
      {about.length ? <span className={styles.hint}>{about.join(', ')}</span> : null}
      {roles.map((role) => (
        <span key={role} className={styles.hint}>
          {role}
        </span>
      ))}
    </li>
  );
}
