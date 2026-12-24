import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { PartyFact } from '../../types/generated';
import { Warning as WarningIcon } from '../../ui/icons';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import type { Catalogue } from './catalogue';
import { capacity, headline, partyHref, period } from './party';
import styles from './Parties.module.css';

export interface FactRowProps {
  fact: PartyFact;
  catalogue: Catalogue;
  actions?: ReactNode;
}

/** One fact: its field, what it says, when it held, and the document that says so. */
export function FactRow({ fact, catalogue, actions }: FactRowProps) {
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
            said
          )}
        </span>
        {more.length > 0 ? <span className={styles.hint}>{more.join(', ')}</span> : null}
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

function Warning({ code }: { code: string }) {
  const { t } = useTranslation();
  const said: Record<string, string> = {
    id_length: t('parties.warnings.id_length', 'Check it: an ID number has 9 or 12 digits.'),
    id_birth_year: t('parties.warnings.id_birth_year', 'Check it: the number does not match the year of birth.'),
    id_sex: t('parties.warnings.id_sex', 'Check it: the number does not match the sex.'),
    tax_code: t('parties.warnings.tax_code', 'Check it: this is not a valid Vietnamese tax code.'),
  };
  return (
    <span className={styles.warning}>
      <WarningIcon fontSize="inherit" aria-hidden="true" />
      {said[code] ?? code}
    </span>
  );
}
