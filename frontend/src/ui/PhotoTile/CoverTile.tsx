import type { ReactNode } from 'react';
import { Button as RACButton } from 'react-aria-components';
import styles from './PhotoTile.module.css';

export interface CoverTileProps {
  image: ReactNode;
  title: string;
  /** A count, usually. */
  meta?: ReactNode;
  onOpen: () => void;
  /** `round` for people. */
  shape?: 'square' | 'round';
  /** Below the words, outside what opens it. */
  footer?: ReactNode;
}

/** Many photos shown by one: an album, a month, a person. */
export function CoverTile({ image, title, meta, onOpen, shape = 'square', footer }: CoverTileProps) {
  return (
    <li className={styles.cover} data-shape={shape}>
      <RACButton className={styles.coverOpen} onPress={onOpen}>
        <span className={styles.coverImage}>{image}</span>
        <span className={styles.coverTitle}>{title}</span>
        {meta ? <span className={styles.coverMeta}>{meta}</span> : null}
      </RACButton>
      {footer}
    </li>
  );
}
