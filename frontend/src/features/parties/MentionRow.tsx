import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { Clue, Mention, Reason } from '../../types/generated';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { aroundHref } from '../relations/address';
import { Answers } from './Answers';
import type { Catalogue } from './catalogue';
import { partyHref } from './party';
import styles from './Parties.module.css';

export interface MentionRowProps {
  mention: Mention;
  catalogue: Catalogue;
  /** Lists the documents the name was found in. */
  showDocuments?: boolean;
}

/** What speaks for and against a record, in words; nothing when only the name does. */
function useReasons() {
  const { t } = useTranslation();
  const same: Partial<Record<Clue, string>> = {
    near_name: t('parties.why.nearName', 'the name differs by one letter'),
    birth_date: t('parties.why.birthDate', 'same date of birth'),
    birth_year: t('parties.why.birthYear', 'same year of birth'),
    phone: t('parties.why.phone', 'same phone number'),
    email: t('parties.why.email', 'same email address'),
    ward: t('parties.why.ward', 'same ward'),
    acquaintance: t('parties.why.acquaintance', 'named with somebody they know'),
  };
  const other: Partial<Record<Clue, string>> = {
    birth_date: t('parties.whyNot.birthDate', 'different date of birth'),
    birth_year: t('parties.whyNot.birthYear', 'different year of birth'),
    phone: t('parties.whyNot.phone', 'different phone number'),
    email: t('parties.whyNot.email', 'different email address'),
    ward: t('parties.whyNot.ward', 'different ward'),
    gender: t('parties.whyNot.gender', 'different sex'),
  };
  return (reasons: readonly Reason[]) => [...new Set(reasons.flatMap((r) => (r.agrees ? same : other)[r.clue] ?? []))].join(', ');
}

/** A name found in documents, and what it can stand for. The answer holds for later documents. */
export function MentionRow({ mention, catalogue, showDocuments = false }: MentionRowProps) {
  const { t } = useTranslation();
  const drawer = useDocumentDrawer();
  const reasonsOf = useReasons();
  const { kind, name, candidates, likely, documents } = mention;
  const about = [...mention.roles.map(catalogue.roleName), ...mention.numbers].join(', ');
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
        {likely.map(({ party, reasons }) => {
          const why = reasonsOf(reasons);
          return why ? (
            <span key={party.id} className={styles.hint}>
              <Link to={partyHref(party)} className={styles.link}>
                {party.name}
              </Link>
              {`: ${why}`}
            </span>
          ) : null;
        })}
        {showDocuments && mention.party_id && mention.document_count > 1 ? (
          <Link to={aroundHref({ party: mention.party_id })} className={styles.link}>
            {t('parties.appearsWith', 'Who it appears with')}
          </Link>
        ) : null}
      </span>
      <Answers kind={kind} name={name} candidates={candidates} />
    </li>
  );
}
