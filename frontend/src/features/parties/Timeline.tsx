import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import type { PartyRecord } from '../../types/generated';
import type { Catalogue } from './catalogue';
import { ageAt, capacity, headline, partyHref, period } from './party';
import styles from './Parties.module.css';

/** Everything on the record that has a date, from first to last. */
export function Timeline({ record, catalogue }: { record: PartyRecord; catalogue: Catalogue }) {
  const { t } = useTranslation();
  const birth = record.facts.find((f) => f.field === 'birth.date' && f.status === 'accepted');
  const dated = record.facts
    .filter((f) => f.status === 'accepted' && (f.start_min ?? f.end_min))
    .sort((a, b) => ((a.start_min ?? a.end_min) as string).localeCompare((b.start_min ?? b.end_min) as string));

  // What follows a death has no age.
  const alive = (age: number) => age > 0 && (!record.life.deceased || age <= (record.life.age ?? 0));

  if (dated.length === 0) {
    return <p className={styles.hint}>{t('parties.timelineEmpty', 'Nothing with a date yet')}</p>;
  }
  return (
    <ol className={styles.list}>
      {dated.map((fact) => {
        const when = period(fact);
        const said = headline(fact);
        const age = ageAt(birth, fact);
        return (
          <li key={fact.id} className={styles.row}>
            <span className={styles.when}>{when}</span>
            <span className={styles.rowMain}>
              <span className={`${styles.value} ${styles.strong}`}>{catalogue.fieldName(record.kind, fact.field, fact.label)}</span>
              {said !== when ? (
                <span className={styles.hint}>
                  {fact.related ? (
                    <Link to={partyHref(fact.related)} className={styles.link}>
                      {said}
                    </Link>
                  ) : (
                    said
                  )}
                </span>
              ) : null}
              {fact.related && capacity(fact.value, fact.related) ? (
                <span className={styles.hint}>{capacity(fact.value, fact.related)}</span>
              ) : null}
              {fact.place && fact.place !== said ? <span className={styles.hint}>{fact.place}</span> : null}
              {age && alive(age.years) ? (
                <span className={styles.meta}>
                  {age.exact
                    ? t('parties.age', { count: age.years, defaultValue: 'aged {{count}}' })
                    : t('parties.aboutAge', { count: age.years, defaultValue: 'aged about {{count}}' })}
                </span>
              ) : null}
            </span>
          </li>
        );
      })}
    </ol>
  );
}
