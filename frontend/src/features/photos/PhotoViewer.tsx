import { useEffect, useMemo, useState, type CSSProperties } from 'react';
import { useTranslation } from 'react-i18next';
import { documentService, photoService } from '../../services/api';
import type { Photo, PhotoDetail, PhotoFace } from '../../types/generated';
import { Button, IconButton, Lightbox, Menu, MenuItem, MenuTrigger, Notice, Spinner, useToast } from '../../ui';
import { Face, Favorite, Info, MoreVert, ZoomIn, ZoomOut } from '../../ui/icons';
import { useIsNarrow } from '../shell';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { formatTaken } from './format';
import { DeletePhotosDialog } from './PhotoActions';
import { PhotoInfo } from './PhotoInfo';
import { largePictures, smallPictures } from './Picture';
import { usePhotoChange, usePhotoData } from './usePhotoData';
import styles from './Photos.module.css';

export interface PhotoViewerProps {
  /** Null while it is closed. */
  id: string | null;
  /** The photos on the page, to go through with the arrows. */
  photos: readonly Photo[];
  onStep: (id: string) => void;
  onClose: () => void;
  /** Asked for when the last photo is near. */
  onNearEnd?: () => void;
}

const NEAR_END = 5;
const loadLarge = (id: string) => () => photoService.image(id, 'large');

/** One photo over the whole window, with what is known about it. */
export function PhotoViewer({ id, photos, onStep, onClose, onNearEnd }: PhotoViewerProps) {
  const { t, i18n } = useTranslation();
  const toast = useToast();
  const isNarrow = useIsNarrow();
  const drawer = useDocumentDrawer();
  const { run } = usePhotoChange();
  const [showInfo, setShowInfo] = useState(!isNarrow);
  const [showFaces, setShowFaces] = useState(false);
  const [zoomed, setZoomed] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const { data, failed, reload } = usePhotoData<PhotoDetail | null>(`photo ${id ?? ''}`, () =>
    id ? photoService.get(id) : Promise.resolve({ data: null }),
  );
  const at = useMemo(() => photos.findIndex((p) => p.id === id), [photos, id]);
  const photo = data ?? photos[at] ?? null;
  const previous = at > 0 ? photos[at - 1] : null;
  const next = at >= 0 ? (photos[at + 1] ?? null) : null;

  useEffect(() => setZoomed(false), [id]);
  useEffect(() => {
    if (id && at >= photos.length - NEAR_END) onNearEnd?.();
    // Only when the photo changes: the list grows by itself.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, at]);
  // The neighbours are there before they are asked for.
  useEffect(() => {
    if (!id) return undefined;
    const waiting = [next, previous].flatMap((p) => (p ? [largePictures.request(p.id, loadLarge(p.id), () => undefined)] : []));
    return () => waiting.forEach((cancel) => cancel());
  }, [id, next, previous]);

  const download = async () => {
    if (!photo) return;
    try {
      await documentService.downloadFile(photo.id, photo.name);
    } catch {
      toast.show({ title: t('photos.downloadFailed', 'Could not download the photo'), tone: 'danger' });
    }
  };
  const favorite = photo?.favorite ?? false;
  const step = (to: Photo | null) => (to ? () => onStep(to.id) : undefined);

  return (
    <>
      <Lightbox
        isOpen={id !== null}
        onClose={onClose}
        title={photo?.name ?? t('photos.photo', 'Photo')}
        meta={photo ? [formatTaken(photo.taken_at, i18n.language), photo.place].filter(Boolean).join(' · ') : undefined}
        onPrevious={step(previous)}
        onNext={step(next)}
        actions={
          <>
            <IconButton
              label={favorite ? t('photos.unfavorite', 'Not a favourite') : t('photos.favorite', 'Favourite')}
              icon={<Favorite fontSize="small" fill={favorite ? 'currentColor' : 'none'} />}
              isDisabled={!photo}
              onPress={() => id && void run(() => photoService.change({ ids: [id], favorite: !favorite }))}
            />
            {data?.faces.length ? (
              <IconButton
                label={showFaces ? t('photos.hideFaces', 'Hide the names on the photo') : t('photos.showFaces', 'Show names on the photo')}
                icon={<Face fontSize="small" />}
                variant={showFaces ? 'secondary' : 'ghost'}
                onPress={() => setShowFaces(!showFaces)}
              />
            ) : null}
            <IconButton
              label={zoomed ? t('photos.zoomOut', 'Fit to the window') : t('photos.zoomIn', 'Zoom in')}
              icon={zoomed ? <ZoomOut fontSize="small" /> : <ZoomIn fontSize="small" />}
              onPress={() => setZoomed(!zoomed)}
            />
            <IconButton
              label={showInfo ? t('photos.hideInfo', 'Hide details') : t('photos.showInfo', 'Show details')}
              icon={<Info fontSize="small" />}
              variant={showInfo ? 'secondary' : 'ghost'}
              onPress={() => setShowInfo(!showInfo)}
            />
            <MenuTrigger>
              <IconButton label={t('photos.more', 'More actions')} icon={<MoreVert fontSize="small" />} />
              <Menu
                aria-label={t('photos.more', 'More actions')}
                onAction={(key) => {
                  if (key === 'document' && id) drawer.open(id);
                  if (key === 'download') void download();
                  if (key === 'delete') setDeleting(true);
                }}
              >
                <MenuItem id="document">{t('photos.openDocument', 'Name, labels and albums')}</MenuItem>
                <MenuItem id="download">{t('photos.download', 'Download the original')}</MenuItem>
                <MenuItem id="delete" danger>
                  {t('photos.delete', 'Delete')}
                </MenuItem>
              </Menu>
            </MenuTrigger>
          </>
        }
        aside={showInfo ? data ? <PhotoInfo photo={data} /> : <Spinner label={t('photos.loading', 'Loading photos')} /> : undefined}
      >
        {failed && !data ? (
          <Notice
            tone="danger"
            title={t('photos.gone', 'This photo cannot be shown')}
            action={
              <Button size="sm" variant="ghost" onPress={reload}>
                {t('document.retry', 'Try again')}
              </Button>
            }
          />
        ) : id ? (
          <Stage key={id} id={id} name={photo?.name ?? ''} zoomed={zoomed} faces={showFaces ? (data?.faces ?? []) : []} />
        ) : null}
      </Lightbox>
      <DeletePhotosDialog
        ids={id ? [id] : []}
        isOpen={deleting}
        onClose={() => setDeleting(false)}
        onDeleted={() => {
          const to = next ?? previous;
          if (to) onStep(to.id);
          else onClose();
        }}
      />
    </>
  );
}

/** The photo, its thumbnail until it is there, and the names of the faces over it. */
function Stage({ id, name, zoomed, faces }: { id: string; name: string; zoomed: boolean; faces: PhotoFace[] }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState<string | null>(() => largePictures.cached(id) ?? smallPictures.cached(`photo ${id}`));
  const [failed, setFailed] = useState(false);
  /** Width by height, once a picture of it is there. */
  const [ratio, setRatio] = useState<number | null>(null);
  useEffect(
    () =>
      largePictures.request(id, loadLarge(id), (loaded) => {
        if (loaded) setUrl(loaded);
        else setFailed(true);
      }),
    [id],
  );
  if (!url) {
    return failed ? (
      <Notice tone="danger" title={t('photos.gone', 'This photo cannot be shown')} />
    ) : (
      <span className={styles.waiting}>
        <Spinner label={t('photos.loadingPhoto', 'Loading the photo')} />
      </span>
    );
  }
  return (
    <div className={styles.stage} data-zoomed={zoomed || undefined} data-own-arrows={zoomed ? '' : undefined} tabIndex={zoomed ? 0 : undefined}>
      <span className={styles.frame} style={{ '--ratio': ratio ?? 1 } as CSSProperties}>
        <img
          src={url}
          alt={name}
          draggable={false}
          onLoad={({ currentTarget: img }) => img.naturalHeight > 0 && setRatio(img.naturalWidth / img.naturalHeight)}
        />
        {faces.map((face) => {
          const [left, top, width, height] = face.area.map((share) => `${share * 100}%`);
          return (
            <span key={face.id} className={styles.face} style={{ left, top, width, height }}>
              <span className={styles.faceName}>{face.person?.name ?? '?'}</span>
            </span>
          );
        })}
      </span>
    </div>
  );
}
