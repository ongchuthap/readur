import { Link } from 'react-router-dom';
import styles from './SectionNav.module.css';

export interface SectionNavItem {
  id: string;
  label: string;
  to: string;
  /** How many wait there; nothing for none. */
  count?: number;
}

export interface SectionNavProps {
  label: string;
  items: readonly SectionNavItem[];
  activeId: string;
}

/** The pages inside a destination; the current one carries `aria-current="page"`. */
export function SectionNav({ label, items, activeId }: SectionNavProps) {
  return (
    <nav aria-label={label} className={styles.nav}>
      <ul className={styles.list}>
        {items.map((item) => (
          <li key={item.id}>
            <Link to={item.to} className={styles.link} aria-current={item.id === activeId ? 'page' : undefined}>
              {item.label}
              {item.count ? <span className={styles.count}>{item.count}</span> : null}
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}
