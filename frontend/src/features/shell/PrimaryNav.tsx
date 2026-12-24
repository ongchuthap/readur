import { Link, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { DESTINATIONS, activeDestination } from './destinations';
import styles from './PrimaryNav.module.css';

export interface PrimaryNavProps {
  /** `top` is the floating bar of a wide screen; `bottom` is the tab bar of a phone, with icons. */
  variant: 'top' | 'bottom';
  label: string;
}

/** The main destinations. The current one carries `aria-current="page"`. */
export function PrimaryNav({ variant, label }: PrimaryNavProps) {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const active = activeDestination(pathname);

  return (
    <nav aria-label={label} className={styles[variant]}>
      <ul className={styles.list}>
        {DESTINATIONS.map((d) => (
          <li key={d.id} className={styles.item}>
            <Link to={d.path} className={styles.link} aria-current={d.id === active ? 'page' : undefined}>
              {variant === 'bottom' ? (
                <span className={styles.icon} aria-hidden="true">
                  {d.icon}
                </span>
              ) : null}
              <span className={styles.label}>{t(d.labelKey, d.fallback)}</span>
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}
