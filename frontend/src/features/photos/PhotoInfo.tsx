import { lazy, Suspense, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { faceService, photoService } from '../../services/api';
import type { PhotoDetail, PhotoFace } from '../../types/generated';
import { Avatar, Button, Facts, IconButton, Menu, MenuItem, MenuTrigger, StatusMark, type Fact } from '../../ui';
import { Edit, MoreVert } from '../../ui/icons';
import { formatBytes } from '../library/format';
import { photosHref } from './filters';
import { formatTaken } from './format';
import { NameDialog, type NameDialogProps } from './NameDialog';
import { useFace } from './Picture';
import { TakenDialog } from './TakenDialog';
import { usePhotoChange } from './usePhotoData';
import styles from './Photos.module.css';

const LocationDialog = lazy(() => import('../map/LocationDialog'));

/** What the numbers of `details` are written with, in every language. */
const written: Record<string, (value: string | number) => string> = {
  aperture: (v) => `ƒ/${v}`,
  iso: (v) => `ISO ${v}`,
  focal_length: (v) => (typeof v === 'number' ? `${v} mm` : v),
};

/** What is known about a photo, and changing it. */
export function PhotoInfo({ photo }: { photo: PhotoDetail }) {
  const { t, i18n } = useTranslation();
  const { run } = usePhotoChange();
  const [dating, setDating] = useState(false);
  const [placing, setPlacing] = useState(false);
  const [naming, setNaming] = useState<NameDialogProps['group']>(null);
  const { lat, lon, details } = photo;
  const located = lat !== null && lon !== null;
  const byHand = photo.taken_from === 'user' || photo.location_from === 'user';

  const exposure = ['exposure', 'aperture', 'iso', 'focal_length']
    .filter((key) => details[key] !== undefined)
    .map((key) => written[key]?.(details[key]) ?? String(details[key]));
  const facts: Fact[] = [
    ...(photo.camera ? [{ label: t('photos.camera', 'Camera'), value: photo.camera }] : []),
    ...(details.lens ? [{ label: t('photos.lens', 'Lens'), value: String(details.lens) }] : []),
    ...(exposure.length ? [{ label: t('photos.exposure', 'Exposure'), value: exposure.join(' · ') }] : []),
    ...(details.altitude !== undefined ? [{ label: t('photos.altitude', 'Altitude'), value: `${details.altitude} m` }] : []),
    ...(photo.width && photo.height ? [{ label: t('photos.size', 'Size'), value: `${photo.width} × ${photo.height}` }] : []),
    { label: t('photos.fileSize', 'File size'), value: formatBytes(photo.file_size, i18n.language) },
    ...(details.artist ? [{ label: t('photos.artist', 'Taken by'), value: String(details.artist) }] : []),
  ];

  return (
    <div className={styles.info}>
      {photo.error ? <StatusMark state="failed" reason={photo.error} /> : null}
      <section className={styles.infoRow} aria-label={t('photos.dateTime', 'Date and time')}>
        <span className={styles.infoWords}>
          <strong>{formatTaken(photo.taken_at, i18n.language)}</strong>
          <span className={styles.hint}>{takenFrom(photo.taken_from)}</span>
        </span>
        <IconButton size="sm" label={t('photos.changeTaken', 'Change the date')} icon={<Edit fontSize="small" />} onPress={() => setDating(true)} />
      </section>
      <section className={styles.infoRow} aria-label={t('photos.place', 'Place')}>
        <span className={styles.infoWords}>
          <strong>{photo.place ?? (located ? `${lat.toFixed(5)}, ${lon.toFixed(5)}` : t('photos.noPlace', 'No place'))}</strong>
          {located ? <Link to={`/map?at=${lat},${lon},15`}>{t('photos.onMap', 'Show on the map')}</Link> : null}
        </span>
        <IconButton size="sm" label={t('photos.changePlace', 'Change the place')} icon={<Edit fontSize="small" />} onPress={() => setPlacing(true)} />
      </section>
      {byHand ? (
        <Button size="sm" variant="ghost" onPress={() => void run(() => photoService.change({ ids: [photo.id], reset: true }))}>
          {t('photos.reset', 'Go back to what the file says')}
        </Button>
      ) : null}
      {photo.faces.length > 0 ? (
        <section aria-label={t('photos.people', 'People')}>
          <h3 className={styles.infoHeading}>{t('photos.people', 'People')}</h3>
          <ul className={styles.faces}>
            {photo.faces.map((face) => (
              <FaceRow
                key={face.id}
                face={face}
                onName={() => setNaming({ id: face.group_id, cover: face.id, person: face.person })}
                onWrong={() => void run(() => faceService.move({ face_ids: [face.id] }))}
                onHide={() => void run(() => faceService.change(face.group_id, { hidden: true }))}
              />
            ))}
          </ul>
        </section>
      ) : null}
      {photo.summary ? <p className={styles.summary}>{photo.summary}</p> : null}
      <Facts items={facts} />

      <TakenDialog photos={[photo]} isOpen={dating} onClose={() => setDating(false)} />
      <NameDialog group={naming} onClose={() => setNaming(null)} />
      {placing ? (
        <Suspense fallback={null}>
          <LocationDialog
            title={t('photos.placeTitle', 'Where was it taken?')}
            initial={located ? { lat, lon } : null}
            canRemove={located}
            onClose={() => setPlacing(false)}
            onSave={(position) =>
              run(() => photoService.change(position ? { ids: [photo.id], position } : { ids: [photo.id], remove_position: true }))
            }
          />
        </Suspense>
      ) : null}
    </div>
  );

  function takenFrom(source: string): string {
    if (source === 'exif') return t('photos.fromCamera', 'From the camera');
    if (source === 'name') return t('photos.fromName', 'From the file name');
    if (source === 'user') return t('photos.fromUser', 'Set by you');
    return t('photos.fromFile', 'From the file’s date: the camera wrote none');
  }
}

function FaceRow({
  face,
  onName,
  onWrong,
  onHide,
}: {
  face: PhotoFace;
  onName: () => void;
  onWrong: () => void;
  onHide: () => void;
}) {
  const { t } = useTranslation();
  const picture = useFace(face.id);
  const name = face.person?.name ?? t('photos.unnamed', 'No name yet');
  return (
    <li className={styles.faceRow}>
      <Avatar name={name} src={picture} />
      <span className={styles.infoWords}>
        <Link to={photosHref(face.person ? { person: face.person.id } : { face: face.group_id })}>{name}</Link>
      </span>
      {face.person ? null : (
        <Button size="sm" variant="ghost" onPress={onName}>
          {t('photos.addName', 'Add name')}
        </Button>
      )}
      <MenuTrigger>
        <IconButton size="sm" label={t('photos.faceMenu', { name, defaultValue: 'Options for {{name}}' })} icon={<MoreVert fontSize="small" />} />
        <Menu
          aria-label={t('photos.faceMenu', { name, defaultValue: 'Options for {{name}}' })}
          onAction={(key) => (key === 'wrong' ? onWrong() : onHide())}
        >
          <MenuItem id="wrong">{t('photos.wrongFace', 'This face is somebody else')}</MenuItem>
          <MenuItem id="hide">{t('photos.hide', 'Do not show this person')}</MenuItem>
        </Menu>
      </MenuTrigger>
    </li>
  );
}
