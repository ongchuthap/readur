import { useId, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Card, Notice } from '../../ui';
import styles from './Home.module.css';

export interface RegionProps {
  title: ReactNode;
  /** A figure beside the title, e.g. how many items the region holds. */
  count?: ReactNode;
  /** Right side of the header: a link or a control. */
  headerAction?: ReactNode;
  children: ReactNode;
}

/** A titled panel on Home. */
export function Region({ title, count, headerAction, children }: RegionProps) {
  const headingId = useId();
  return (
    <Card as="section" padding="lg" aria-labelledby={headingId} className={styles.region}>
      <header className={styles.regionHead}>
        <span className={styles.regionTitleRow}>
          <h2 id={headingId} className={styles.regionTitle}>
            {title}
          </h2>
          {count !== undefined ? <span className={styles.regionCount}>{count}</span> : null}
        </span>
        {headerAction ? <div className={styles.regionAction}>{headerAction}</div> : null}
      </header>
      {children}
    </Card>
  );
}

export interface RegionErrorProps {
  message: ReactNode;
  onRetry: () => void;
}

/** Inline failure notice with a retry, so one failing call never blanks the page. */
export function RegionError({ message, onRetry }: RegionErrorProps) {
  const { t } = useTranslation();
  return (
    <Notice
      tone="danger"
      title={message}
      action={
        <Button size="sm" variant="ghost" onPress={onRetry}>
          {t('board.retry', 'Retry')}
        </Button>
      }
    />
  );
}
