import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link, useNavigate } from 'react-router-dom';
import { mapService } from '../../services/api';
import type { MapPlace, MapPlaces, PhotoCluster, Position, UnplacedAddress } from '../../types/generated';
import { Avatar, Button, EmptyState, PhotoTile, Skeleton } from '../../ui';
import { LocationOn } from '../../ui/icons';
import type { Catalogue } from '../parties/catalogue';
import { partyHref, period } from '../parties/party';
import { photosHref } from '../photos/filters';
import { describePhoto } from '../photos/format';
import { Picture } from '../photos/Picture';
import { usePhotoChange } from '../photos/usePhotoData';
import type { PhotoList } from '../photos/usePhotos';
import LocationDialog from './LocationDialog';
import { boundsParam } from './places';
import styles from './Map.module.css';

const LISTED = 200;

/** The photos under one pin. */
export function PhotosHere({
  cluster,
  list,
  onOpen,
  onZoom,
}: {
  cluster: PhotoCluster;
  list: PhotoList;
  onOpen: (id: string) => void;
  onZoom: () => void;
}) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  return (
    <div className={styles.panelBody}>
      <h2 className={styles.panelTitle}>
        {t('photos.count', { count: cluster.count, defaultValue: '{{count}} photos', defaultValue_one: '1 photo' })}
      </h2>
      {list.photos[0]?.place ? <p className={styles.hint}>{list.photos[0].place}</p> : null}
      <span className={styles.actions}>
        {cluster.count > 1 ? (
          <Button size="sm" onPress={onZoom}>
            {t('map.closer', 'Look closer')}
          </Button>
        ) : null}
        <Button size="sm" variant="ghost" onPress={() => navigate(photosHref({ bounds: boundsParam(cluster) }))}>
          {t('map.openInPhotos', 'Open in Photos')}
        </Button>
      </span>
      {list.loaded ? (
        <ul className={styles.photos}>
          {list.photos.map((photo) => (
            <PhotoTile key={photo.id} label={describePhoto(photo, i18n.language)} image={<Picture of={{ photo: photo.id }} />} onOpen={() => onOpen(photo.id)} />
          ))}
        </ul>
      ) : (
        <Skeleton height={180} label={t('photos.loading', 'Loading photos')} />
      )}
      {list.hasMore ? (
        <Button variant="ghost" size="sm" onPress={list.loadMore}>
          {t('map.morePhotos', 'More photos')}
        </Button>
      ) : null}
    </div>
  );
}

interface Editing {
  address: string;
  position: Position | null;
  pinned: boolean;
}

/** Opens the picker for an address, and pins it. */
function usePinning(onChanged: () => void) {
  const { t } = useTranslation();
  const { run } = usePhotoChange();
  const [editing, setEditing] = useState<Editing | null>(null);
  const dialog = editing ? (
    <LocationDialog
      title={editing.address}
      initial={editing.position}
      canRemove={editing.pinned}
      onClose={() => setEditing(null)}
      onSave={async (position) => {
        const ok = await run(() => mapService.pin(editing.address, position), t('map.pinned', 'The address was put on the map'));
        if (ok) onChanged();
        return ok;
      }}
    />
  ) : null;
  return { edit: setEditing, dialog };
}

/** Who has an address under one pin. */
export function PlacesHere({
  places,
  catalogue,
  onChanged,
}: {
  places: MapPlace[];
  catalogue: Catalogue | null;
  onChanged: () => void;
}) {
  const { t } = useTranslation();
  const { edit, dialog } = usePinning(onChanged);
  const precision = (place: MapPlace) => {
    if (place.pinned) return t('map.byHand', 'Placed by you');
    if (place.precision === 'exact') return t('map.exact', 'Exact place');
    if (place.precision === 'street') return t('map.street', 'In this street; the house is not known');
    if (place.precision === 'town') return t('map.town', 'About here: the middle of the commune or town');
    return t('map.region', 'Somewhere in this province');
  };
  return (
    <div className={styles.panelBody}>
      <h2 className={styles.panelTitle}>{t('map.addressesHere', { count: places.length, defaultValue: '{{count}} addresses here', defaultValue_one: '1 address here' })}</h2>
      <ul className={styles.places}>
        {places.map((place) => (
          <li key={place.fact_id} className={styles.place}>
            <span className={styles.placeName}>
              <Avatar name={place.party.name} size="sm" />
              <Link to={partyHref(place.party)}>{place.party.name}</Link>
            </span>
            <span>{place.address}</span>
            <span className={styles.meta}>
              {[catalogue?.fieldName(place.party.kind, place.field), period(place)].filter(Boolean).join(' · ')}
            </span>
            <span className={styles.meta}>{precision(place)}</span>
            <Button size="sm" variant="ghost" onPress={() => edit({ address: place.address, position: place, pinned: place.pinned })}>
              {t('map.setExact', 'Set the exact place')}
            </Button>
          </li>
        ))}
      </ul>
      {dialog}
    </div>
  );
}

/** Every address, as a list: what the map says to whoever cannot see it, and those it cannot show. */
export function PlaceList({
  found,
  shown,
  catalogue,
  onPick,
  onChanged,
}: {
  found: MapPlaces | null;
  shown: MapPlace[];
  catalogue: Catalogue | null;
  onPick: (place: MapPlace) => void;
  onChanged: () => void;
}) {
  const { t } = useTranslation();
  const { edit, dialog } = usePinning(onChanged);
  if (!found) return <Skeleton lines={6} label={t('map.loadingPlaces', 'Loading addresses')} />;
  if (found.places.length === 0 && found.unplaced.length === 0) {
    return (
      <EmptyState
        icon={<LocationOn fontSize="inherit" />}
        title={t('map.noAddresses', 'No addresses yet')}
        description={t('map.noAddressesHint', 'Addresses, birthplaces and offices in the records of people and organisations show up here, and photos where they were taken.')}
      />
    );
  }
  return (
    <div className={styles.panelBody}>
      {found.unplaced.length > 0 ? (
        <section aria-label={t('map.unplaced', 'Not on the map')}>
          <h2 className={styles.panelTitle}>{t('map.unplaced', 'Not on the map')}</h2>
          <p className={styles.hint}>{t('map.unplacedHint', 'No place in these addresses is known. Put them on the map yourself.')}</p>
          <ul className={styles.places}>
            {found.unplaced.map((address: UnplacedAddress) => (
              <li key={address.fact_id} className={styles.place}>
                <Link to={partyHref(address.party)}>{address.party.name}</Link>
                <span>{address.address}</span>
                <Button size="sm" variant="ghost" onPress={() => edit({ address: address.address, position: null, pinned: false })}>
                  {t('map.place', 'Put it on the map')}
                </Button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <section aria-label={t('map.addresses', 'Addresses')}>
        <h2 className={styles.panelTitle}>{t('map.addresses', 'Addresses')}</h2>
        <ul className={styles.places}>
          {shown.slice(0, LISTED).map((place) => (
            <li key={place.fact_id}>
              <Button variant="ghost" className={styles.placeButton} onPress={() => onPick(place)}>
                <span className={styles.placeWords}>
                  <strong>{place.party.name}</strong>
                  <span>{place.address}</span>
                  <span className={styles.meta}>{catalogue?.fieldName(place.party.kind, place.field)}</span>
                </span>
              </Button>
            </li>
          ))}
        </ul>
        {shown.length > LISTED ? <p className={styles.hint}>{t('map.moreAddresses', { count: shown.length - LISTED, defaultValue: 'and {{count}} more on the map', defaultValue_one: 'and 1 more on the map' })}</p> : null}
      </section>
      {dialog}
    </div>
  );
}
