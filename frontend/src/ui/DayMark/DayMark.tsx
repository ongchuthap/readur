import { useTranslation } from 'react-i18next';
import styles from './DayMark.module.css';

/** A calendar day ("2027-02-06") the way a wall calendar shows it: the number large, its month under it. */
export function DayMark({ date }: { date: string }) {
  const { i18n } = useTranslation();
  const at = new Date(`${date}T00:00:00Z`);
  const part = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(i18n.language, { ...options, timeZone: 'UTC' }).format(at);
  return (
    <time dateTime={date} className={styles.day}>
      <span className={styles.number}>{part({ day: 'numeric' })}</span>
      <span className={styles.month}>{part({ month: 'short' })}</span>
    </time>
  );
}
