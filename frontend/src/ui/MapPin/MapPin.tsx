import type { ReactNode } from 'react';
import { Button as RACButton } from 'react-aria-components';
import styles from './MapPin.module.css';

export interface MapPinProps {
  /** What is here, in words. */
  label: string;
  /** A photo of what is here. */
  image?: ReactNode;
  /** What kind of thing is here, without a photo. */
  icon?: ReactNode;
  /** How many things are here; shown from two. */
  count?: number;
  isSelected?: boolean;
  onPress: () => void;
}

/** A mark on a map: a small photo or an icon, with a count. Its middle is on the place. */
export function MapPin({ label, image, icon, count = 1, isSelected = false, onPress }: MapPinProps) {
  return (
    <RACButton
      className={styles.pin}
      data-kind={image ? 'photo' : 'icon'}
      data-selected={isSelected || undefined}
      aria-label={label}
      aria-pressed={isSelected}
      onPress={onPress}
    >
      <span className={styles.what} aria-hidden="true">
        {image ?? icon}
      </span>
      {count > 1 ? (
        <span className={styles.count} aria-hidden="true">
          {count}
        </span>
      ) : null}
    </RACButton>
  );
}
