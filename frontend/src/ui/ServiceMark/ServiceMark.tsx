import type { ReactNode } from 'react';
import styles from './ServiceMark.module.css';

export interface ServiceMarkProps {
  /** Its mark in `public/service-marks.svg`. */
  icon?: string | null;
  /** The icon of its kind of service, for one without a mark. */
  fallback: ReactNode;
}

/**
 * The mark of an online service. One colour for all of them, so that a list of thirty stays calm.
 * Decorative: the row says the name.
 */
export function ServiceMark({ icon, fallback }: ServiceMarkProps) {
  return (
    <span className={styles.mark} aria-hidden="true">
      {icon ? (
        <svg width="1em" height="1em" fill="currentColor">
          <use href={`/service-marks.svg#${icon}`} />
        </svg>
      ) : (
        fallback
      )}
    </span>
  );
}
