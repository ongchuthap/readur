import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { faceService, partyService, photoService } from '../../services/api';
import { Avatar, Button, EmptyState, FilterChip, IconButton, Menu, MenuItem, MenuTrigger, SearchField, Segmented } from '../../ui';
import { MoreVert, PhotoLibrary } from '../../ui/icons';
import { partyHref } from '../parties';
import { monthLabel } from '../library/months';
import { toApi, useUrlFilter } from './filters';
import { LoadFailed } from './LoadFailed';
import { NameDialog } from './NameDialog';
import { Overviews } from './Overviews';
import { PhotoActions } from './PhotoActions';
import { PhotoGrid, PhotoGridSkeleton } from './PhotoGrid';
import { useFace } from './Picture';
import { useNamedPeople, usePhotoChange, usePhotoData } from './usePhotoData';
import type { PhotoList } from './usePhotos';
import styles from './Photos.module.css';

type By = 'years' | 'months' | 'all';
const SEARCH_DELAY_MS = 300;

export interface LibraryViewProps {
  list: PhotoList;
  onOpen: (id: string) => void;
  onAdd: () => void;
}

/** Every photo, or those a search, a person, an album or a place keeps. */
export function LibraryView({ list, onOpen, onAdd }: LibraryViewProps) {
  const { t, i18n } = useTranslation();
  const { filter, change } = useUrlFilter();
  const [by, setBy] = useState<By>('all');
  const inAddress = filter.q ?? '';
  const [text, setText] = useState(inAddress);
  // The words this field put in the address last, or took from it.
  const known = useRef(inAddress);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const person = usePerson(filter.person, filter.face);
  const albums = usePhotoData(filter.album ? 'albums' : 'no albums', () =>
    filter.album ? photoService.albums() : Promise.resolve({ data: [] }),
  ).data;
  const key = JSON.stringify(filter);

  useEffect(() => setSelected(new Set()), [key]);
  // Someone picked from a photo, or the Back button, brings an address with other words, or none.
  useEffect(() => {
    if (inAddress === known.current) return;
    known.current = inAddress;
    setText(inAddress);
  }, [inAddress]);
  useEffect(() => {
    const words = text.trim();
    if (words === known.current) return undefined;
    const timer = setTimeout(() => {
      known.current = words;
      change({ q: words || undefined }, { replace: true });
    }, SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  }, [text, change]);

  // A photo that is gone, or left the filter, is not acted on.
  const chosen = useMemo(() => list.photos.filter((p) => selected.has(p.id)), [list.photos, selected]);
  const toggle = (id: string, on: boolean) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
  const isFiltered = Object.keys(filter).length > 0;
  const overview = { ...toApi(filter), to: undefined };

  return (
    <div className={styles.stack}>
      {person ? <PersonBar person={person} onLeft={() => change({ person: undefined, face: undefined })} /> : null}
      <div className={styles.bar}>
        <SearchField
          className={styles.search}
          aria-label={t('photos.search', 'Search photos')}
          placeholder={t('photos.searchPlaceholder', 'Person, place, album, camera…')}
          value={text}
          onChange={setText}
        />
        <Segmented<By>
          label={t('photos.by', 'Show by')}
          items={[
            { id: 'years', label: t('photos.years', 'Years') },
            { id: 'months', label: t('photos.months', 'Months') },
            { id: 'all', label: t('photos.all', 'All') },
          ]}
          value={by}
          onChange={setBy}
        />
      </div>
      <div className={styles.chips}>
        <FilterChip
          label={t('photos.favorites', 'Favourites')}
          isActive={!!filter.favorites}
          onPress={() => change({ favorites: filter.favorites ? undefined : '1' })}
        />
        <FilterChip
          label={t('photos.unlocated', 'Without a place')}
          isActive={!!filter.located}
          onPress={() => change({ located: filter.located ? undefined : '0' })}
        />
        <FilterChip
          label={t('photos.papers', 'Pictures of documents')}
          isActive={!!filter.papers}
          onPress={() => change({ papers: filter.papers ? undefined : '1' })}
        />
        {filter.person && person === null ? <RecordChip id={filter.person} onClear={() => change({ person: undefined })} /> : null}
        {filter.album ? (
          <FilterChip
            label={t('photos.album', 'Album')}
            value={albums?.find((a) => a.id === filter.album)?.name}
            isActive
            onClear={() => change({ album: undefined })}
          />
        ) : null}
        {filter.until ? (
          <FilterChip
            label={t('photos.until', 'Up to')}
            value={monthLabel(filter.until.slice(0, 7), i18n.language)}
            isActive
            onClear={() => change({ until: undefined })}
          />
        ) : null}
        {filter.bounds ? (
          <FilterChip label={t('photos.inArea', 'In one place on the map')} isActive onClear={() => change({ bounds: undefined })} />
        ) : null}
      </div>

      {by !== 'all' ? (
        <Overviews
          by={by}
          filter={overview}
          onPick={(until) => {
            change({ until });
            setBy('all');
          }}
        />
      ) : list.failed && list.photos.length === 0 ? (
        <LoadFailed onRetry={list.reload} />
      ) : !list.loaded ? (
        <PhotoGridSkeleton label={t('photos.loading', 'Loading photos')} />
      ) : list.photos.length === 0 ? (
        <EmptyState
          icon={<PhotoLibrary fontSize="inherit" />}
          title={isFiltered ? t('photos.noneMatch', 'No photo matches') : t('photos.none', 'No photos yet')}
          description={
            isFiltered
              ? undefined
              : t('photos.noneHint', 'Every picture you add to Readur shows up here, unless it shows a document. You can also drop photos on this page.')
          }
          action={
            isFiltered ? (
              <Button
                onPress={() =>
                  change({ q: undefined, person: undefined, face: undefined, album: undefined, until: undefined, bounds: undefined, favorites: undefined, papers: undefined, located: undefined })
                }
              >
                {t('photos.showAll', 'Show all photos')}
              </Button>
            ) : (
              <Button variant="primary" onPress={onAdd}>
                {t('photos.add', 'Add photos')}
              </Button>
            )
          }
        />
      ) : (
        <PhotoGrid photos={list.photos} selected={selected} onToggle={toggle} onOpen={onOpen} hasMore={list.hasMore} onMore={list.loadMore} />
      )}
      <PhotoActions selected={chosen} onClear={() => setSelected(new Set())} faceGroup={person?.groupId} papers={!!filter.papers} />
    </div>
  );
}

interface ShownPerson {
  groupId: string;
  cover: string;
  name: string | null;
  recordId: string | null;
}

/** Whose photos are on screen, by their record or by their group of faces. Undefined until known. */
function usePerson(recordId: string | undefined, groupId: string | undefined): ShownPerson | null | undefined {
  const named = useNamedPeople();
  const { data: faces } = usePhotoData(`faces ${groupId ?? ''}`, () =>
    groupId ? faceService.faces(groupId) : Promise.resolve({ data: [] }),
  );
  if (recordId) {
    if (!named) return undefined;
    const group = named.find((g) => g.person?.id === recordId);
    return group ? { groupId: group.id, cover: group.cover_face_id, name: group.person?.name ?? null, recordId } : null;
  }
  if (groupId && !faces) return undefined;
  return groupId && faces?.length ? { groupId, cover: faces[0].id, name: null, recordId: null } : null;
}

/** Whose record the photos belong to, when no face of theirs is known: an organisation, say. */
function RecordChip({ id, onClear }: { id: string; onClear: () => void }) {
  const { t } = useTranslation();
  const { data } = usePhotoData(`record ${id}`, () => partyService.get(id));
  return <FilterChip label={t('photos.ofRecord', 'Of')} value={data?.name} isActive onClear={onClear} />;
}

function PersonBar({ person, onLeft }: { person: ShownPerson; onLeft: () => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { change } = useUrlFilter();
  const { run } = usePhotoChange();
  const [naming, setNaming] = useState(false);
  const face = useFace(person.cover);
  const name = person.name ?? t('photos.unnamed', 'No name yet');
  const group = {
    id: person.groupId,
    cover: person.cover,
    person: person.recordId ? { id: person.recordId, name, kind: 'person' as const } : null,
  };
  return (
    <div className={styles.person}>
      <Avatar size="lg" name={name} src={face} />
      <h2 className={styles.personName}>{name}</h2>
      {person.recordId ? null : (
        <Button variant="primary" size="sm" onPress={() => setNaming(true)}>
          {t('photos.addName', 'Add name')}
        </Button>
      )}
      <MenuTrigger>
        <IconButton label={t('photos.personOptions', 'Options for this person')} icon={<MoreVert fontSize="small" />} />
        <Menu
          aria-label={t('photos.personOptions', 'Options for this person')}
          onAction={(key) => {
            if (key === 'record' && person.recordId) navigate(partyHref({ id: person.recordId, kind: 'person' }));
            if (key === 'rename') setNaming(true);
            if (key === 'hide') void run(() => faceService.change(person.groupId, { hidden: true })).then((ok) => ok && onLeft());
          }}
        >
          {person.recordId ? <MenuItem id="record">{t('photos.openRecord', 'Open their record')}</MenuItem> : null}
          {person.recordId ? <MenuItem id="rename">{t('photos.wrongName', 'This is somebody else')}</MenuItem> : null}
          <MenuItem id="hide">{t('photos.hide', 'Do not show this person')}</MenuItem>
        </Menu>
      </MenuTrigger>
      <NameDialog
        group={naming ? group : null}
        onClose={() => setNaming(false)}
        onNamed={(record) => change({ person: record.id, face: undefined }, { replace: true })}
      />
    </div>
  );
}
