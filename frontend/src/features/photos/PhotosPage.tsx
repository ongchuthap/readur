import { useMemo, useRef, useState, type DragEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { useDrawerParam } from '../../lib/useDrawerParam';
import { Button, ProgressBar, Tab, TabList, TabPanel, Tabs } from '../../ui';
import { Add } from '../../ui/icons';
import { PageHeader } from '../shell';
import { AlbumsView } from './AlbumsView';
import { photosHref, toApi, useUrlFilter, type UrlFilter } from './filters';
import { SkippedFiles } from './SkippedFiles';
import { LibraryView } from './LibraryView';
import { PeopleView } from './PeopleView';
import { PhotoViewer } from './PhotoViewer';
import { usePhotoStatus } from './usePhotoData';
import { usePhotos } from './usePhotos';
import { usePhotoUpload } from './usePhotoUpload';
import styles from './Photos.module.css';

/** The URL param naming the photo open over the page. */
export const PHOTO_PARAM = 'photo';
const VIEWS = ['library', 'people', 'albums'] as const;
type View = (typeof VIEWS)[number];
/** Browsers do not know HEIC as an image. */
const ACCEPT = 'image/*,.heic,.heif';
/** The server keeps drawings (SVG) as documents only. */
const isPicture = (file: File) => /^image\/(?!svg)/.test(file.type) || /\.(heic|heif)$/i.test(file.name);

/** The photo library: every photo by date, the people in them, and albums. */
export function PhotosPage() {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const view: View = VIEWS.find((v) => v === params.get('view')) ?? 'library';
  const { filter } = useUrlFilter();
  const api = useMemo(() => toApi(filter), [filter]);
  const list = usePhotos(api);
  const status = usePhotoStatus();
  const viewer = useDrawerParam(PHOTO_PARAM);
  const upload = usePhotoUpload();
  const input = useRef<HTMLInputElement>(null);
  const [dropping, setDropping] = useState(false);
  const [skipped, setSkipped] = useState<string[]>([]);
  const add = (files: FileList | null) => {
    const all = [...(files ?? [])];
    setSkipped(all.filter((file) => !isPicture(file)).map((file) => file.name));
    upload.add(all.filter(isPicture));
  };

  const show = (next: UrlFilter) => navigate(photosHref(next));
  const count = (n: number) => n.toLocaleString(i18n.language);
  const holdsFiles = (e: DragEvent) => e.dataTransfer.types.includes('Files');
  const meta = status
    ? [
        status.waiting > 0 ? t('photos.reading', { count: status.waiting, n: count(status.waiting), defaultValue: '{{n}} being read' }) : null,
        status.waiting === 0 && status.faces_waiting > 0 && status.faces_enabled && status.faces_installed
          ? t('photos.readingFaces', { count: status.faces_waiting, n: count(status.faces_waiting), defaultValue: 'looking for faces in {{n}}' })
          : null,
        status.failed > 0 ? t('photos.unreadable', { count: status.failed, n: count(status.failed), defaultValue: '{{n}} could not be read' }) : null,
      ]
        .filter(Boolean)
        .join(', ')
    : undefined;

  return (
    <div
      className={styles.page}
      data-dropping={dropping || undefined}
      onDragOver={(e) => {
        if (!holdsFiles(e)) return;
        e.preventDefault();
        setDropping(true);
      }}
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setDropping(false)}
      onDrop={(e) => {
        if (!holdsFiles(e)) return;
        e.preventDefault();
        setDropping(false);
        add(e.dataTransfer.files);
      }}
    >
      <PageHeader
        title={t('photos.title', 'Photos')}
        figure={status ? t('photos.count', { count: status.photos, defaultValue: '{{count}} photos', defaultValue_one: '1 photo' }) : undefined}
        meta={meta}
        actions={
          <Button variant="ghost" icon={<Add fontSize="inherit" />} onPress={() => input.current?.click()}>
            {t('photos.add', 'Add photos')}
          </Button>
        }
      />
      <input
        ref={input}
        type="file"
        multiple
        hidden
        accept={ACCEPT}
        aria-label={t('photos.add', 'Add photos')}
        onChange={(e) => {
          add(e.target.files);
          e.target.value = '';
        }}
      />
      <SkippedFiles names={skipped} onDismiss={() => setSkipped([])} />
      {upload.progress ? (
        <ProgressBar
          label={t('photos.adding', { ...upload.progress, defaultValue: 'Adding photos: {{done}} of {{total}}' })}
          value={(100 * upload.progress.done) / upload.progress.total}
        />
      ) : null}
      <Tabs selectedKey={view} onSelectionChange={(key) => key !== view && setParams(key === 'library' ? {} : { view: String(key) })}>
        <TabList look="pills" aria-label={t('photos.views', 'Views')}>
          <Tab id="library">{t('photos.library', 'Library')}</Tab>
          <Tab id="people">{t('photos.people', 'People')}</Tab>
          <Tab id="albums">{t('photos.albums', 'Albums')}</Tab>
        </TabList>
        <TabPanel id="library" className={styles.panel}>
          <LibraryView list={list} onOpen={viewer.open} onAdd={() => input.current?.click()} />
        </TabPanel>
        <TabPanel id="people" className={styles.panel}>
          <PeopleView status={status} onOpen={show} />
        </TabPanel>
        <TabPanel id="albums" className={styles.panel}>
          <AlbumsView onOpen={(album) => show({ album })} />
        </TabPanel>
      </Tabs>
      <PhotoViewer id={viewer.id} photos={list.photos} onStep={viewer.step} onClose={viewer.close} onNearEnd={list.loadMore} />
    </div>
  );
}
