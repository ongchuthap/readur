import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { PartyKind, UpcomingDate } from '../../types/generated';
import { Button, Card, EmptyState, Notice, Segmented, Skeleton } from '../../ui';
import { CalendarToday } from '../../ui/icons';
import type { Catalogue } from './catalogue';
import { formatDay, partyHref } from './party';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

const RANGES = ['30', '90', '365'] as const;

/** Birthdays, death anniversaries, other anniversaries and papers running out. */
export function UpcomingDates({ kind, catalogue }: { kind: PartyKind; catalogue: Catalogue }) {
  const { t, i18n } = useTranslation();
  const [days, setDays] = useState<string>('90');
  const { data, failed, reload } = useLoaded(`${kind} ${days}`, () => partyService.dates(kind, Number(days)));

  const what = (d: UpcomingDate): string => {
    const field = catalogue.fieldName(d.party.kind, d.field);
    switch (d.kind) {
      case 'birthday':
        return d.years
          ? t('parties.dates.birthday', { years: d.years, defaultValue: 'Birthday · turns {{years}}' })
          : t('parties.dates.birthdayPlain', 'Birthday');
      case 'memorial':
        return [
          t('parties.dates.memorial', 'Death anniversary'),
          d.lunar ? t('parties.dates.lunar', { day: d.lunar, defaultValue: '{{day}} in the lunar calendar' }) : null,
          d.years ? t('parties.dates.years', { count: d.years, defaultValue: '{{count}} years' }) : null,
        ]
          .filter(Boolean)
          .join(' · ');
      case 'expiry':
        return t('parties.dates.expiry', { what: field, defaultValue: '{{what}} expires' });
      default:
        return d.years ? `${field} · ${t('parties.dates.years', { count: d.years, defaultValue: '{{count}} years' })}` : field;
    }
  };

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
        <Notice
          tone="danger"
          title={t('parties.loadFailed', 'Could not load')}
          action={
            <Button size="sm" variant="ghost" onPress={reload}>
              {t('document.retry', 'Try again')}
            </Button>
          }
        />
      ) : !data ? (
        <Skeleton lines={4} label={t('shell.loading', 'Loading')} />
      ) : data.length === 0 ? (
        <EmptyState
          icon={<CalendarToday fontSize="inherit" />}
          title={t('parties.dates.none', 'No dates coming up')}
          description={t('parties.dates.noneHint', 'Record dates of birth and death, or when a paper expires, and they show up here.')}
        />
      ) : (
        <Card>
          <ul className={styles.list}>
            {data.map((d) => (
              <li key={`${d.fact_id} ${d.kind} ${d.date}`} className={styles.row}>
                <time dateTime={d.date} className={styles.when}>
                  {formatDay(d.date, i18n.language)}
                </time>
                <span className={styles.rowMain}>
                  <Link to={partyHref(d.party)} className={styles.link}>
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
