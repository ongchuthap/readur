import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { Card, DayMark, EmptyState, Segmented, Skeleton } from '../../ui';
import { CalendarToday } from '../../ui/icons';
import type { Catalogue } from './catalogue';
import { upcomingDates, useDateText } from './dates';
import { LoadFailed } from './LoadFailed';
import { usePartyLink } from './party';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

const RANGES = ['30', '90', '365'] as const;

/** Birthdays, death anniversaries, other anniversaries and papers running out. */
export function UpcomingDates({ catalogue }: { catalogue: Catalogue }) {
  const { t } = useTranslation();
  const link = usePartyLink();
  const what = useDateText(catalogue);
  const [days, setDays] = useState<string>('90');
  const { data, failed, reload } = useLoaded(days, async () => ({ data: await upcomingDates(Number(days)) }));

  return (
    <div className={styles.stack}>
      <Segmented
        label={t('parties.dates.range', 'How far ahead')}
        items={RANGES.map((id) => ({
          id,
          label: t('parties.dates.days', { count: Number(id), defaultValue: '{{count}} days' }),
        }))}
        value={days}
        onChange={setDays}
      />
      {failed ? (
        <LoadFailed onRetry={reload} />
      ) : !data ? (
        <Skeleton lines={4} label={t('shell.loading', 'Loading')} />
      ) : data.length === 0 ? (
        <EmptyState
          icon={<CalendarToday fontSize="inherit" />}
          title={t('parties.dates.none', 'No dates coming up')}
          description={t('parties.dates.noneHint', 'Record dates of birth and death, or when a paper expires, and they show up here.')}
        />
      ) : (
        <Card padding="lg" className={styles.narrow}>
          <ul className={styles.list}>
            {data.map((d) => (
              <li key={`${d.fact_id} ${d.kind} ${d.date}`} className={`${styles.row} ${styles.centered}`}>
                <DayMark date={d.date} />
                <span className={styles.rowMain}>
                  <Link {...link(d.party.id)} className={styles.link}>
                    {d.party.name}
                  </Link>
                  <span className={styles.hint}>{what(d)}</span>
                </span>
              </li>
            ))}
          </ul>
        </Card>
      )}
    </div>
  );
}
