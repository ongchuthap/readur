import { useTranslation } from 'react-i18next';
import { Link, useNavigate } from 'react-router-dom';
import { photoService } from '../../services/api';
import { Avatar, PhotoTile, type AvatarProps } from '../../ui';
import { photosHref } from './filters';
import { describePhoto } from './format';
import { Picture, useFace } from './Picture';
import { usePhotoData } from './usePhotoData';
import styles from './Photos.module.css';

const SHOWN = 6;

/** The latest photos of a person or organisation, with a way to all of them. Nothing without any. */
export function RecordPhotos({ partyId }: { partyId: string }) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const { data } = usePhotoData(`of ${partyId}`, () => photoService.list({ party_id: partyId }, { limit: SHOWN }));
  if (!data || data.photos.length === 0) return null;
  const href = photosHref({ person: partyId });
  return (
    <section aria-label={t('photos.title', 'Photos')}>
      <ul className={styles.strip}>
        {data.photos.map((photo) => (
          <PhotoTile
            key={photo.id}
            label={describePhoto(photo, i18n.language)}
            image={<Picture of={{ photo: photo.id }} />}
            onOpen={() => navigate(`${href}&photo=${photo.id}`)}
          />
        ))}
      </ul>
      <Link to={href}>{t('map.openInPhotos', 'Open in Photos')}</Link>
    </section>
  );
}

/** A person as their face in a photo, or anyone as their initials. */
export function FaceAvatar({ faceId, ...rest }: Omit<AvatarProps, 'src'> & { faceId?: string | null }) {
  return <Avatar {...rest} src={useFace(faceId)} />;
}
