import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { photoService, type PhotoFilter } from '../../services/api';
import type { PhotoMonth } from '../../types/generated';
import { CoverTile } from '../../ui';
import { monthLabel, monthRange } from '../library/months';
import { LoadFailed } from './LoadFailed';
import { PhotoGridSkeleton } from './PhotoGrid';
import { Picture } from './Picture';
import { usePhotoData } from './usePhotoData';
import styles from './Photos.module.css';

const keyOf = (m: PhotoMonth) => `${String(m.year).padStart(4, '0')}-${String(m.month).padStart(2, '0')}`;

export interface OverviewsProps {
  by: 'years' | 'months';
  filter: PhotoFilter;
  /** Shows the photos up to this day (YYYY-MM-DD). */
  onPick: (until: string) => void;
}

/** One cover per year or month, to find the way in a large library. */
export function Overviews({ by, filter, onPick }: OverviewsProps) {
  const { t, i18n } = useTranslation();
  const { data, failed, reload } = usePhotoData(`months ${JSON.stringify(filter)}`, () => photoService.months(filter));
  const years = useMemo(() => {
    const found = new Map<number, PhotoMonth[]>();
    for (const m of data ?? []) found.set(m.year, [...(found.get(m.year) ?? []), m]);
    return [...found];
  }, [data]);
  const count = (n: number) => t('photos.count', { count: n, defaultValue: '{{count}} photos', defaultValue_one: '1 photo' });

  if (failed && !data) return <LoadFailed onRetry={reload} />;
  if (!data) return <PhotoGridSkeleton label={t('photos.loading', 'Loading photos')} rows={1} />;
  if (by === 'years') {
    return (
      <ul className={styles.covers}>
        {years.map(([year, months]) => (
          <CoverTile
            key={year}
            image={<Picture of={{ photo: months[0].cover_id }} />}
            title={String(year)}
            meta={count(months.reduce((sum, m) => sum + m.count, 0))}
            onOpen={() => onPick(`${year}-12-31`)}
          />
        ))}
      </ul>
    );
  }
  return (
    <div className={styles.months}>
      {years.map(([year, months]) => (
        <section key={year} className={styles.month} data-many="" aria-label={String(year)}>
          <h2 className={styles.monthHeading}>{year}</h2>
          <ul className={styles.covers}>
            {months.map((m) => (
              <CoverTile
                key={m.month}
                image={<Picture of={{ photo: m.cover_id }} />}
                title={monthLabel(keyOf(m), i18n.language)}
                meta={count(m.count)}
                onOpen={() => onPick(monthRange(keyOf(m))?.to ?? '')}
              />
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
