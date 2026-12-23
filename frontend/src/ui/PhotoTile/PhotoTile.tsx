import type { ReactNode } from 'react';
import { Button as RACButton } from 'react-aria-components';
import { Checkbox } from '../Checkbox';
import { Favorite } from '../icons';
import styles from './PhotoTile.module.css';

export interface PhotoTileProps {
  /** What the photo is, for whoever cannot see it: name, day, place. */
  label: string;
  /** Fills the square; an `img` is cropped to it. */
  image: ReactNode;
  onOpen: () => void;
  /** With `selectLabel`, adds a checkbox that appears on hover, focus or selection. */
  onSelectionChange?: (selected: boolean) => void;
  selectLabel?: string;
  isSelected?: boolean;
  /** Others are selected: pressing the photo selects it instead of opening it. */
  isSelecting?: boolean;
  /** Marks it with a heart; the words say so to assistive tech. */
  favoriteLabel?: string;
}

/** One photo of a wall of photos: a square without a frame or caption. */
export function PhotoTile({
  label,
  image,
  onOpen,
  onSelectionChange,
  selectLabel,
  isSelected = false,
  isSelecting = false,
  favoriteLabel,
}: PhotoTileProps) {
  return (
    <li className={styles.tile} data-selected={isSelected || undefined} data-selecting={isSelecting || undefined}>
      <RACButton
        className={styles.open}
        aria-label={favoriteLabel ? `${label}, ${favoriteLabel}` : label}
        onPress={() => (isSelecting && onSelectionChange ? onSelectionChange(!isSelected) : onOpen())}
      >
        {image}
      </RACButton>
      {favoriteLabel ? (
        <span className={styles.favorite} aria-hidden="true">
          <Favorite fontSize="inherit" fill="currentColor" />
        </span>
      ) : null}
      {onSelectionChange && selectLabel ? (
        <span className={styles.check}>
          <Checkbox aria-label={selectLabel} isSelected={isSelected} onChange={onSelectionChange} />
        </span>
      ) : null}
    </li>
  );
}
