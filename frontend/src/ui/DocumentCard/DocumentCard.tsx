import type { CSSProperties, ReactNode } from 'react';
import { Button as RACButton, Link, type LinkProps } from 'react-aria-components';
import { Checkbox } from '../Checkbox';
import styles from './DocumentCard.module.css';

export interface CardLabel {
  id: string;
  name: string;
  color?: string;
}

export interface DocumentCardProps {
  /** The name as shown, without the file ending. */
  title: string;
  /** The whole name for assistive tech, when it differs from the title. */
  fullName?: string;
  /** The page or picture, typically `DocumentThumbnail size="page"`. */
  thumbnail: ReactNode;
  /** A paper lies on the table with a shadow; a photo is a picture with soft corners. */
  kind?: 'paper' | 'photo';
  /**
   * Width divided by height, for a flex row of cards at one height (`--shelf-height`). Without it
   * all cards crop to one shape.
   */
  ratio?: number;
  /** One quiet line: who sent it, or when and where it was taken. */
  meta?: ReactNode;
  /** Only for a document that is not simply finished: being read, failed. */
  status?: ReactNode;
  /** Shown as colour dots; their names are the tooltip and the accessible text. */
  labels?: readonly CardLabel[];
  /** The word for "not opened yet"; with it the title carries a blue dot. */
  newLabel?: string;
  /** Opens as a link when set; otherwise the title is a button calling `onOpen`. */
  href?: string;
  /** With `href`, what the router gets along with it (history state, say). */
  routerOptions?: LinkProps['routerOptions'];
  onOpen?: () => void;
  isSelected?: boolean;
  /** With `selectLabel`, adds a selection checkbox that appears on hover, focus or selection. */
  onSelectionChange?: (selected: boolean) => void;
  selectLabel?: string;
  /** Icon buttons shown on hover and focus. */
  quickActions?: ReactNode;
  as?: 'li' | 'div' | 'article';
}

const SHOWN_LABELS = 5;

function LabelDots({ labels }: { labels: readonly CardLabel[] }) {
  const names = labels.map((l) => l.name).join(', ');
  return (
    <span className={styles.dots} role="img" aria-label={names} title={names}>
      {labels.slice(0, SHOWN_LABELS).map((l) => (
        <span key={l.id} className={styles.dot} style={l.color ? ({ '--label-color': l.color } as CSSProperties) : undefined} />
      ))}
    </span>
  );
}

/** A document lying on the page: its paper or picture without a frame, then its name and one quiet line. */
export function DocumentCard({
  title,
  fullName,
  thumbnail,
  kind = 'paper',
  ratio,
  meta,
  status,
  labels,
  newLabel,
  href,
  routerOptions,
  onOpen,
  isSelected,
  onSelectionChange,
  selectLabel,
  quickActions,
  as: El = 'li',
}: DocumentCardProps) {
  const name = fullName && fullName !== title ? fullName : undefined;
  const body = (
    <>
      <span className={styles.thumb} data-thumb="" style={ratio ? { aspectRatio: ratio } : undefined}>
        {thumbnail}
      </span>
      <span className={styles.name}>
        {newLabel ? <span className={styles.new} aria-hidden="true" /> : null}
        <span className={styles.nameText}>{title}</span>
      </span>
    </>
  );
  return (
    <El
      className={styles.card}
      style={ratio ? ({ '--ratio': ratio } as CSSProperties) : undefined}
      data-shaped={ratio ? true : undefined}
      data-kind={kind}
      data-selected={isSelected || undefined}
      data-changed={newLabel ? true : undefined}
    >
      {href ? (
        <Link href={href} routerOptions={routerOptions} className={styles.open} onPress={onOpen} aria-label={name}>
          {body}
        </Link>
      ) : (
        <RACButton className={styles.open} onPress={onOpen} aria-label={name}>
          {body}
        </RACButton>
      )}
      <span className={styles.details} data-details="">
        {newLabel ? <span className="visually-hidden">{newLabel}</span> : null}
        {status ?? (meta ? <span className={styles.meta}>{meta}</span> : null)}
        {labels?.length ? <LabelDots labels={labels} /> : null}
      </span>
      {onSelectionChange && selectLabel ? (
        <span className={styles.check} data-card-check="">
          <Checkbox aria-label={selectLabel} isSelected={!!isSelected} onChange={onSelectionChange} />
        </span>
      ) : null}
      {quickActions ? <span className={styles.actions}>{quickActions}</span> : null}
    </El>
  );
}
