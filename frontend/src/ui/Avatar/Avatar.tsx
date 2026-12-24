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

/** What nearly every company is called before and after its own name. */
const LEGAL_FORM =
  /^(tổng )?công ty( (trách nhiệm hữu hạn|tnhh|cổ phần|cp|một thành viên|mtv|hợp danh))* |([, ]+(ltd|limited|inc|llc|corp|corporation|co|company|plc|gmbh|ag|sarl|jsc)\.?)+$/gi;

const initials = (name: string, kind: AvatarProps['kind']) => {
  const whole = name.normalize('NFC').trim().replace(/\s+/g, ' ');
  const own = (kind === 'organization' && whole.replace(LEGAL_FORM, '')) || whole;
  const parts = own.split(' ');
  const raw = parts.length > 1 ? parts[0][0] + parts[parts.length - 1][0] : own.slice(0, 2);
  return raw.toUpperCase();
};

/** The face or initials of a person, or the logo or initials of an organisation; the full name is the accessible name. */
export function Avatar({ name, kind = 'person', size = 'md', src, className }: AvatarProps) {
  return (
    <span role="img" aria-label={name} data-kind={kind} className={cx(styles.avatar, styles[size], className)}>
      {src ? <img className={styles.face} src={src} alt="" /> : <span aria-hidden="true">{initials(name, kind)}</span>}
    </span>
  );
}
