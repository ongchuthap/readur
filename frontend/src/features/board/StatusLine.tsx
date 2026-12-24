import { Link } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import type { QueueFigures } from './data';
import { formatCount } from './format';
import styles from './Home.module.css';

export interface StatusLineProps {
  /** Documents that arrived today, and over the last seven days; undefined until known. */
  today: number | undefined;
  week: number | undefined;
  /** Queue figures; null when this user cannot see the queue, undefined until known. */
  queue: QueueFigures | null | undefined;
  isPaused: boolean;
}

/** What came in and what is still being read, in a sentence or two. Nothing about a queue at rest. */
export function StatusLine({ today, week, queue, isPaused }: StatusLineProps) {
  const { t, i18n } = useTranslation();
  const n = (v: number) => formatCount(v, i18n.language);
  const busy = queue ? queue.processing + queue.pending : 0;

  const arrived =
    today === undefined || week === undefined
      ? null
      : today > 0
        ? t('home.status.today', '{{formatted}} new today.', { count: today, formatted: n(today) })
        : week > 0
          ? t('home.status.week', '{{formatted}} new this week.', { count: week, formatted: n(week) })
          : t('home.status.nothing', 'Nothing new this week.');
  const reading =
    busy === 0
      ? null
      : isPaused
        ? t('home.status.paused', '{{formatted}} wait, reading is paused.', { count: busy, formatted: n(busy) })
        : t('home.status.reading', '{{formatted}} being read.', { count: busy, formatted: n(busy) });

  return (
    <p className={styles.status} role="group" aria-label={t('home.status.label', 'Summary')}>
      {arrived}{' '}
      {reading ? (
        <Link className={styles.link} to="/intake">
          {reading}
        </Link>
      ) : null}
    </p>
  );
}
