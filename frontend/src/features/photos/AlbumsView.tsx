import { useTranslation } from 'react-i18next';
import { photoService } from '../../services/api';
import { CoverTile, EmptyState } from '../../ui';
import { Folder } from '../../ui/icons';
import { LoadFailed } from './LoadFailed';
import { PhotoGridSkeleton } from './PhotoGrid';
import { Picture } from './Picture';
import { usePhotoData } from './usePhotoData';
import styles from './Photos.module.css';

/** The groups of documents that have photos in them. */
export function AlbumsView({ onOpen }: { onOpen: (id: string) => void }) {
  const { t } = useTranslation();
  const { data, failed, reload } = usePhotoData('albums', () => photoService.albums());
  if (failed && !data) return <LoadFailed onRetry={reload} />;
  if (!data) return <PhotoGridSkeleton label={t('photos.loading', 'Loading photos')} rows={1} />;
  if (data.length === 0) {
    return (
      <EmptyState
        icon={<Folder fontSize="inherit" />}
        title={t('photos.noAlbums', 'No albums yet')}
        description={t('photos.noAlbumsHint', 'Select photos in the library and add them to an album. Albums are the same groups your documents are in.')}
      />
    );
  }
  return (
    <ul className={styles.covers}>
      {data.map((album) => (
        <CoverTile
          key={album.id}
          image={<Picture of={{ photo: album.cover_id }} />}
          title={album.name}
          meta={t('photos.count', { count: album.count, defaultValue: '{{count}} photos', defaultValue_one: '1 photo' })}
          onOpen={() => onOpen(album.id)}
        />
      ))}
    </ul>
  );
}
