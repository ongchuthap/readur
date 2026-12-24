import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { PartyFact } from '../../types/generated';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { useAccountWords } from './accountWords';
import type { Catalogue } from './catalogue';
import { partyHref, period, yearOf } from './party';
import type { Services } from './services';
import { Warning } from './Warning';
import own from './Accounts.module.css';
import styles from './Parties.module.css';

export interface AccountRowProps {
  fact: PartyFact;
  catalogue: Catalogue;
  services: Services;
  actions?: ReactNode;
}

/** One account: its service, what it is known by, and what else is recorded of it. */
export function AccountRow({ fact, catalogue, services, actions }: AccountRowProps) {
  const { t } = useTranslation();
  const words = useAccountWords();
  const drawer = useDocumentDrawer();
  const service = services.find(fact.service);
  const name = services.nameOf(fact) ?? catalogue.fieldName(fact.party.kind, fact.field, fact.label);
  const { details, document } = fact;
  const said = fact.identifier ?? fact.value;
  const opens = fact.logins.filter((login) => login.role === 'login' && login.value !== said).map((login) => login.value);
  const more = [
    details?.state && details.state !== 'active' ? words.state[details.state] : null,
    details?.holder,
    details?.display_name,
    service?.generic || !service ? null : fact.issuer,
    fact.place,
    // An end alone would read "– 2018".
    fact.end && !fact.start ? t('accounts.until', { year: yearOf(fact.end) ?? fact.end, defaultValue: 'to {{year}}' }) : period(fact),
    opens.length ? t('accounts.opensWith', { what: opens.join(', '), defaultValue: 'opens with {{what}}' }) : null,
    fact.note,
  ].filter((part) => part && part !== said);

  return (
    <li className={own.account}>
      {services.mark(service)}
      <span className={own.about}>
        <span className={own.serviceName}>{name}</span>
        <span className={own.identifier}>
          {fact.url ? (
            <a href={fact.url} target="_blank" rel="noreferrer" className={styles.link}>
              {said || fact.url}
            </a>
          ) : (
            said
          )}
        </span>
        {more.length > 0 ? <span className={own.hint}>{more.join(', ')}</span> : null}
        {fact.related ? (
          <span className={own.hint}>
            {t('accounts.keptBy', 'Looked after by')}{' '}
            <Link to={partyHref(fact.related)} className={styles.link}>
              {fact.related.name}
            </Link>
          </span>
        ) : null}
        {fact.warning ? <Warning code={fact.warning} /> : null}
        {fact.quote ? <q className={styles.quote}>{fact.quote}</q> : null}
        {document ? (
          <span className={own.hint}>
            {t('parties.source', 'Source:')}{' '}
            <Link to={drawer.href(document.id)} replace={drawer.id !== null} state={drawer.linkState} className={styles.link}>
              {document.name}
            </Link>
          </span>
        ) : null}
      </span>
      {actions ? <span className={own.actions}>{actions}</span> : null}
    </li>
  );
}
