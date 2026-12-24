import { Link } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { DayMark, Skeleton } from '../../ui';
import { useCatalogue } from '../parties/catalogue';
import { upcomingDates, useDateText } from '../parties/dates';
import { partyHref, UPCOMING_PATH } from '../parties/party';
import { Region, RegionError } from './Region';
import { useResource } from './useResource';
import styles from './Home.module.css';

const SHOWN = 4;
const DAYS_AHEAD = 90;

/** Birthdays, death anniversaries and papers running out in the next three months. */
export function ComingUp() {
  const { t } = useTranslation();
  const catalogue = useCatalogue();
  const what = useDateText(catalogue);
  const { data, error, reload } = useResource(() => upcomingDates(DAYS_AHEAD));
  return (
    <Region
      title={t('home.dates.title', 'Coming up')}
      headerAction={
        <Link className={styles.link} to={UPCOMING_PATH}>
          {t('home.dates.all', 'All dates')}
        </Link>
      }
    >
      {error && !data ? (
        <RegionError message={t('home.dates.error', 'The coming dates could not be loaded.')} onRetry={reload} />
      ) : !data || !catalogue ? (
        <Skeleton lines={3} label={t('board.loading', 'Loading')} />
      ) : data.length === 0 ? (
        <p className={styles.note}>
          {t('home.dates.none', 'No birthdays, anniversaries or expiry dates in the next three months.')}
        </p>
      ) : (
        <ul className={styles.rows}>
          {data.slice(0, SHOWN).map((d) => (
            <li key={`${d.fact_id} ${d.kind} ${d.date}`}>
              <Link to={partyHref(d.party)} className={styles.row}>
                <DayMark date={d.date} />
                <span className={styles.rowText}>
                  <span className={styles.rowTitle}>{d.party.name}</span>
                  <span className={styles.rowDetail}>{what(d)}</span>
                </span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </Region>
  );
}
