import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { PartyFact } from '../../types/generated';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { AccountRow } from './AccountRow';
import type { Catalogue } from './catalogue';
import { capacity, headline, partyHref, period } from './party';
import { useServices } from './services';
import { Warning } from './Warning';
import { WikiText } from './WikiText';
import styles from './Parties.module.css';

export interface FactRowProps {
  fact: PartyFact;
  catalogue: Catalogue;
  actions?: ReactNode;
}

/** One fact: its field, what it says, when it held, and the document that says so. */
export function FactRow(props: FactRowProps) {
  const services = useServices();
  const { fact, catalogue } = props;
  const isAccount = catalogue.find(fact.party.kind, fact.field)?.shape === 'account';
  return isAccount && services ? <AccountRow {...props} services={services} /> : <PlainRow {...props} />;
}

function PlainRow({ fact, catalogue, actions }: FactRowProps) {
  const { t } = useTranslation();
  const drawer = useDocumentDrawer();
  const said = headline(fact);
  const isId = catalogue.find(fact.party.kind, fact.field)?.shape === 'id';
  const more = [
    fact.related ? capacity(fact.value, fact.related) : null,
    isId && fact.start ? t('parties.issuedOn', { date: fact.start, defaultValue: 'issued {{date}}' }) : null,
    isId && fact.end ? t('parties.expiresOn', { date: fact.end, defaultValue: 'expires {{date}}' }) : null,
    isId ? null : period(fact),
    fact.place,
    fact.number,
    fact.issuer,
    fact.note,
  ].filter((part) => part && part !== said);
  const evidence = fact.document;

  return (
    <li className={styles.fact}>
      <span className={styles.label}>{catalogue.fieldName(fact.party.kind, fact.field, fact.label)}</span>
      <span className={styles.rowMain}>
        <span className={styles.value}>
          {fact.related ? (
            <Link to={partyHref(fact.related)} className={styles.link}>
              {fact.related.name}
            </Link>
          ) : (
            <WikiText>{said}</WikiText>
          )}
        </span>
        {more.length > 0 ? (
          <span className={styles.hint}>
            <WikiText>{more.join(', ')}</WikiText>
          </span>
        ) : null}
        {fact.warning ? <Warning code={fact.warning} /> : null}
        {fact.quote ? <q className={styles.quote}>{fact.quote}</q> : null}
        {evidence ? (
          <span className={styles.hint}>
            {t('parties.source', 'Source:')}{' '}
            <Link to={drawer.href(evidence.id)} replace={drawer.id !== null} state={drawer.linkState} className={styles.link}>
              {evidence.name}
            </Link>
          </span>
        ) : null}
      </span>
      {actions ? <span className={styles.actions}>{actions}</span> : null}
    </li>
  );
}
