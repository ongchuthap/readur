import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { cx } from '../shared/FieldParts';
import styles from './Network.module.css';

export interface NodeCardProps {
  /** `Avatar` or `KindMark` at size `md`. */
  mark?: ReactNode;
  name: string;
  /** What it is, in a few words. */
  line?: string;
  /** Everything the picture says about it, for whoever cannot see the picture. */
  label?: string;
  /** Nobody confirmed that it exists: a broken outline, and say so in `line` or `label`. */
  isTentative?: boolean;
  isSelected?: boolean;
  /** Linked with the selected one. */
  isLinked?: boolean;
  /** The one the picture is about. Drawn stronger. */
  isMiddle?: boolean;
  /** Without it the card is not a button. */
  onPress?: () => void;
}

type Rest = Pick<ButtonHTMLAttributes<HTMLElement>, 'tabIndex' | 'onKeyDown' | 'onFocus' | 'className'>;

/** Somebody or something in a network or a family tree. */
export const NodeCard = forwardRef<HTMLButtonElement, NodeCardProps & Rest>(function NodeCard(
  { mark, name, line, label, isTentative, isSelected, isLinked, isMiddle, onPress, className, ...rest },
  ref,
) {
  const look = {
    className: cx(styles.card, className),
    'data-tentative': isTentative || undefined,
    'data-selected': isSelected || undefined,
    'data-linked': isLinked || undefined,
    'data-middle': isMiddle || undefined,
  };
  const body = (
    <>
      {mark ? (
        <span className={styles.mark} aria-hidden="true">
          {mark}
        </span>
      ) : null}
      <span className={styles.words} aria-hidden={label ? 'true' : undefined}>
        <span className={styles.name}>{name}</span>
        {line ? <span className={styles.line}>{line}</span> : null}
      </span>
      {label ? <span className="visually-hidden">{label}</span> : null}
    </>
  );
  if (!onPress) return <span {...look}>{body}</span>;
  return (
    <button ref={ref} type="button" {...look} {...rest} aria-pressed={!!isSelected} onClick={onPress}>
      {body}
    </button>
  );
});
