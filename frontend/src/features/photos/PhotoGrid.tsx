import { useEffect, useId, useMemo, useRef, type CSSProperties, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { Photo } from '../../types/generated';
import { PhotoTile, Skeleton } from '../../ui';
import { groupByMonth, monthLabel } from '../library/months';
import { describePhoto, placesOf } from './format';
import { Picture } from './Picture';
import styles from './Photos.module.css';

export interface PhotoGridProps {
  photos: readonly Photo[];
  selected: ReadonlySet<string>;
  onToggle: (id: string, selected: boolean) => void;
  onOpen: (id: string) => void;
  hasMore: boolean;
  onMore: () => void;
}

/** A wall of photos under the months they were taken in. The next page loads before its end is reached. */
export function PhotoGrid({ photos, selected, onToggle, onOpen, hasMore, onMore }: PhotoGridProps) {
  const { t } = useTranslation();
  const months = useMemo(() => groupByMonth(photos, (p) => p.taken_at), [photos]);
  return (
    <div className={styles.months}>
      {months.map((month) => (
        <Month
          key={month.key}
          month={month.key}
          photos={month.items}
          selected={selected}
          onToggle={onToggle}
          onOpen={onOpen}
        />
      ))}
      {hasMore ? (
        <More key={photos.length} onMore={onMore}>
          <PhotoGridSkeleton label={t('photos.loadingMore', 'Loading more photos')} rows={1} />
        </More>
      ) : null}
    </div>
  );
}

/** With more, a month takes the whole width. */
const FEW = 5;

function Month({
  month,
  photos,
  selected,
  onToggle,
  onOpen,
}: { month: string; photos: Photo[] } & Pick<PhotoGridProps, 'selected' | 'onToggle' | 'onOpen'>) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const places = useMemo(() => placesOf(photos), [photos]);
  return (
    <section
      aria-labelledby={id}
      className={styles.month}
      data-many={photos.length > FEW || undefined}
      style={{ '--photos': photos.length } as CSSProperties}
    >
      <h2 id={id} className={styles.monthHeading}>
        {monthLabel(month, i18n.language)}
        {places ? <span className={styles.monthPlaces}>{places}</span> : null}
      </h2>
      <ul className={styles.grid}>
        {photos.map((photo) => (
          <PhotoTile
            key={photo.id}
            label={describePhoto(photo, i18n.language)}
            image={<Picture of={{ photo: photo.id }} />}
            onOpen={() => onOpen(photo.id)}
            isSelected={selected.has(photo.id)}
            isSelecting={selected.size > 0}
            onSelectionChange={(next) => onToggle(photo.id, next)}
            selectLabel={t('photos.select', { name: photo.name, defaultValue: 'Select {{name}}' })}
            favoriteLabel={photo.favorite ? t('photos.favorite', 'Favourite') : undefined}
          />
        ))}
      </ul>
    </section>
  );
}

/** Asks for the next page when it comes near the window. */
function More({ onMore, children }: { onMore: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const latest = useRef(onMore);
  latest.current = onMore;
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      latest.current();
      return undefined;
    }
    // Fast scrolling can bring it in and out again within one report; it was reached all the same.
    const reached = (entries: IntersectionObserverEntry[]) => entries.some((e) => e.isIntersecting) && latest.current();
    const observer = new IntersectionObserver(reached, { rootMargin: '1200px' });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return (
    <div ref={ref} className={styles.more}>
      {children}
    </div>
  );
}

const ROW = 6;

export function PhotoGridSkeleton({ label, rows = 3 }: { label: string; rows?: number }) {
  return (
    <div className={styles.grid} role="status" aria-label={label}>
      {Array.from({ length: rows * ROW }, (_, i) => (
        <Skeleton key={i} height="100%" className={styles.skeleton} />
      ))}
    </div>
  );
}
