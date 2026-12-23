import { useCallback, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useLocation, useSearchParams } from 'react-router-dom';
import { mapService } from '../../services/api';
import { useDrawerParam } from '../../lib/useDrawerParam';
import type { FoundPlace, MapPlace, PhotoCluster } from '../../types/generated';
import { Card, FilterChip, IconButton, MapPin, Notice, SearchField, Skeleton } from '../../ui';
import { Business, Close, LocationOn, Person } from '../../ui/icons';
import { PageHeader } from '../shell';
import { useCatalogue } from '../parties/catalogue';
import { Picture } from '../photos/Picture';
import { PhotoViewer } from '../photos/PhotoViewer';
import { usePhotoData } from '../photos/usePhotoData';
import { usePhotos } from '../photos/usePhotos';
import { FoundPlaces } from './LocationDialog';
import { MapCanvas, Pin, type MapHandle, type MapView } from './MapCanvas';
import { boundsOf, boundsParam, clusterPlaces, parseAt } from './places';
import { PhotosHere, PlaceList, PlacesHere } from './panels';
import { useMapConfig } from './useMapConfig';
import { usePlaceSearch } from './usePlaceSearch';
import styles from './Map.module.css';

const VIETNAM = { west: 102, south: 8, east: 110, north: 23.5 };
const LAYERS = ['photos', 'person', 'organization'] as const;
type Layer = (typeof LAYERS)[number];
/** The URL names the layers that are off, so a plain link shows everything. */
const OFF = 'off';

const KIND_ICON = {
  person: <Person fontSize="inherit" />,
  organization: <Business fontSize="inherit" />,
  both: <LocationOn fontSize="inherit" />,
};

type Chosen = { photos: PhotoCluster } | { places: MapPlace[] } | null;

/** Where the photos were taken, and where people and organisations live, were born and work. */
export function MapPage() {
  const { t } = useTranslation();
  const config = useMapConfig();
  const catalogue = useCatalogue();
  const location = useLocation();
  const [params, setParams] = useSearchParams();
  const partyId = params.get('party');
  const off = new Set((params.get(OFF) ?? '').split(','));
  const shows = (layer: Layer) => !off.has(layer);
  const viewer = useDrawerParam('photo');
  const map = useRef<MapHandle>(null);
  const [view, setView] = useState<MapView | null>(null);
  const [chosen, setChosen] = useState<Chosen>(null);

  const places = usePhotoData(`places ${partyId ?? ''}`, () => mapService.places(partyId ? { party_id: partyId } : {}));
  // Everything as a few squares of the world: only to know where to start.
  const extent = usePhotoData(`extent ${partyId ?? ''}`, () =>
    partyId ? mapService.photos({ party_id: partyId }, 0) : mapService.photos({}, 0),
  );
  const [at] = useState(() => parseAt(params.get('at')));
  const isReady = at !== null || ((places.data || places.failed) && (extent.data || extent.failed));
  const start = useMemo(
    () => at ?? boundsOf(places.data?.places ?? [], extent.data ?? []) ?? VIETNAM,
    [at, places.data, extent.data],
  );

  const clusters = usePhotoData(
    view ? `clusters ${view.zoom} ${boundsParam(view.bounds)} ${partyId ?? ''}` : 'no view',
    () => (view ? mapService.photos({ bounds: boundsParam(view.bounds), party_id: partyId ?? undefined }, view.zoom) : Promise.resolve({ data: [] })),
  );
  // While the next part loads, what was there stays.
  const lastClusters = useRef<PhotoCluster[]>([]);
  if (clusters.data) lastClusters.current = clusters.data;
  const photoPins = shows('photos') ? (clusters.data ?? lastClusters.current) : [];

  const shown = useMemo(
    () => (places.data?.places ?? []).filter((p) => !off.has(p.party.kind)),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [places.data, params.get(OFF)],
  );
  const zoom = view?.zoom ?? 0;
  const placePins = useMemo(() => clusterPlaces(shown, zoom), [shown, zoom]);
  // The records may have changed while a pin was open.
  const chosenPlaces =
    chosen && 'places' in chosen
      ? chosen.places.flatMap((p) => places.data?.places.find((now) => now.fact_id === p.fact_id) ?? [])
      : [];

  const change = useCallback(
    (key: string, value: string | null) =>
      setParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (value) next.set(key, value);
          else next.delete(key);
          return next;
        },
        { replace: true, state: location.state },
      ),
    [setParams, location.state],
  );
  // While the next page loads this one is still there, but the address is no longer its own.
  const [page] = useState(() => window.location.pathname);
  const onView = (next: MapView) => {
    if (window.location.pathname !== page) return;
    setView(next);
    change('at', `${next.center.lat.toFixed(5)},${next.center.lon.toFixed(5)},${next.zoom}`);
  };
  const toggle = (layer: Layer) => {
    const next = LAYERS.filter((l) => (l === layer ? shows(l) : !shows(l)));
    change(OFF, next.join(',') || null);
    setChosen(null);
  };

  const here = usePhotos(useMemo(
    () => (chosen && 'photos' in chosen ? { bounds: boundsParam(chosen.photos), party_id: partyId ?? undefined } : { bounds: '0,0,0,0' }),
    [chosen, partyId],
  ));
  const partyName = partyId ? (places.data?.places[0]?.party.name ?? places.data?.unplaced[0]?.party.name) : undefined;

  return (
    <div className={styles.page}>
      <PageHeader title={t('map.title', 'Map')} />
      <div className={styles.bar}>
        <Search canAskOnline={config?.geocoder ?? false} onPick={(place) => map.current?.fly(place, 13)} />
        <div className={styles.chips}>
          <FilterChip label={t('map.photos', 'Photos')} isActive={shows('photos')} onPress={() => toggle('photos')} />
          <FilterChip label={t('map.people', 'People')} isActive={shows('person')} onPress={() => toggle('person')} />
          <FilterChip label={t('map.organizations', 'Organisations')} isActive={shows('organization')} onPress={() => toggle('organization')} />
          {partyId ? <FilterChip label={t('map.only', 'Only')} value={partyName} isActive onClear={() => change('party', null)} /> : null}
        </div>
      </div>
      {places.failed && !places.data ? <Notice tone="danger" title={t('map.placesFailed', 'Could not load the addresses')} /> : null}
      {config && !config.background ? (
        <Notice tone="info" title={t('map.noBackground', 'The background of the map is turned off on this server (MAP_TILE_URL)')} />
      ) : null}
      <div className={styles.split}>
        {config && isReady ? (
          <MapCanvas ref={map} className={styles.map} label={t('map.title', 'Map')} config={config} start={start} onView={onView} onPress={() => setChosen(null)}>
            {photoPins.map((c) => (
              <Pin key={`${c.cover_id} ${c.lat} ${c.lon}`} at={c} side="below">
                <MapPin
                  label={t('map.photosHere', { count: c.count, defaultValue: '{{count}} photos taken here', defaultValue_one: '1 photo taken here' })}
                  image={<Picture of={{ photo: c.cover_id }} />}
                  count={c.count}
                  isSelected={!!chosen && 'photos' in chosen && chosen.photos.cover_id === c.cover_id}
                  onPress={() => setChosen({ photos: c })}
                />
              </Pin>
            ))}
            {placePins.map((c) => (
              <Pin key={c.key} at={c.at} side="above" front>
                <MapPin
                  label={
                    c.places.length === 1
                      ? `${c.places[0].party.name}, ${c.places[0].address}`
                      : t('map.addressesHere', { count: c.places.length, defaultValue: '{{count}} addresses here', defaultValue_one: '1 address here' })
                  }
                  icon={KIND_ICON[c.kind ?? 'both']}
                  count={c.places.length}
                  isSelected={chosenPlaces.some((p) => c.places.includes(p))}
                  onPress={() => setChosen({ places: c.places })}
                />
              </Pin>
            ))}
          </MapCanvas>
        ) : (
          <Skeleton height="100%" className={styles.map} label={t('map.loading', 'Loading the map')} />
        )}
        <Card as="section" className={styles.panel} aria-label={t('map.here', 'What is here')}>
          {chosen ? (
            <IconButton className={styles.closePanel} size="sm" label={t('map.back', 'Back to all addresses')} icon={<Close fontSize="small" />} onPress={() => setChosen(null)} />
          ) : null}
          {chosen && 'photos' in chosen ? (
            <PhotosHere cluster={chosen.photos} list={here} onOpen={viewer.open} onZoom={() => map.current?.fit(chosen.photos)} />
          ) : chosenPlaces.length > 0 ? (
            <PlacesHere places={chosenPlaces} catalogue={catalogue} onChanged={places.reload} />
          ) : (
            <PlaceList
              found={places.data}
              shown={shown}
              catalogue={catalogue}
              onChanged={places.reload}
              onPick={(place) => {
                setChosen({ places: [place] });
                map.current?.fly(place, 13);
              }}
            />
          )}
        </Card>
      </div>
      <PhotoViewer id={viewer.id} photos={here.photos} onStep={viewer.step} onClose={viewer.close} onNearEnd={here.loadMore} />
    </div>
  );
}

function Search({ onPick, canAskOnline }: { onPick: (place: FoundPlace) => void; canAskOnline: boolean }) {
  const { t } = useTranslation();
  const [query, setQuery] = useState('');
  const box = useRef<HTMLDivElement>(null);
  const { found, failed, isAsking, askOnline } = usePlaceSearch(query.trim());
  return (
    <div ref={box} className={styles.search}>
      <SearchField
        aria-label={t('map.search', 'Find a place')}
        placeholder={t('map.searchPlaceholder', 'Name, address or latitude, longitude')}
        value={query}
        onChange={setQuery}
      />
      {found || failed ? (
        <Card padding="sm" className={styles.results}>
          {failed ? <Notice tone="danger" title={t('map.searchFailed', 'Could not search for places')} /> : null}
          <FoundPlaces
            found={found ?? []}
            onAskOnline={canAskOnline ? askOnline : undefined}
            isAsking={isAsking}
            onPick={(place) => {
              // The list goes away, and the focus with it.
              box.current?.querySelector('input')?.focus();
              setQuery('');
              onPick(place);
            }}
          />
        </Card>
      ) : null}
    </div>
  );
}
