import type { ReactNode } from 'react';
import { Business, Cloud, Description, LocationOn, Person, PhotoLibrary } from '../icons';
import styles from './KindMark.module.css';

export type Kind = 'person' | 'organization' | 'document' | 'photo' | 'place' | 'source';

const ICONS: Record<Kind, ReactNode> = {
  person: <Person fontSize="inherit" />,
  organization: <Business fontSize="inherit" />,
  document: <Description fontSize="inherit" />,
  photo: <PhotoLibrary fontSize="inherit" />,
  place: <LocationOn fontSize="inherit" />,
  source: <Cloud fontSize="inherit" />,
};

/** What kind of thing a row is about, as an icon. Decorative: the row says it in words. */
export function KindMark({ kind }: { kind: Kind }) {
  return (
    <span className={styles.mark} data-kind={kind} aria-hidden="true">
      {ICONS[kind]}
    </span>
  );
}
