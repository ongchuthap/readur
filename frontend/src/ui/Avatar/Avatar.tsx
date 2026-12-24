import { cx } from '../shared/FieldParts';
import styles from './Avatar.module.css';

export interface AvatarProps {
  name: string;
  /** A person is a disc, an organisation a rounded square, so the two differ without colour. */
  kind?: 'person' | 'organization' | 'account';
  size?: 'sm' | 'md' | 'lg' | 'xl';
  /** Their face or logo; the initials show without one. */
  src?: string | null;
  className?: string;
}

const initials = (name: string) => {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  const raw = parts.length > 1 ? parts[0][0] + parts[parts.length - 1][0] : name.trim().slice(0, 2);
  return raw.toUpperCase();
};

/** The face or initials of a person, or the logo or initials of an organisation; the full name is the accessible name. */
export function Avatar({ name, kind = 'person', size = 'md', src, className }: AvatarProps) {
  return (
    <span role="img" aria-label={name} data-kind={kind} className={cx(styles.avatar, styles[size], className)}>
      {src ? <img className={styles.face} src={src} alt="" /> : <span aria-hidden="true">{initials(name)}</span>}
    </span>
  );
}
