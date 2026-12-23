import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { FoundPlace, Position } from '../../types/generated';
import { Button, Dialog, MapPin, Notice, SearchField, Skeleton, TruncatedText } from '../../ui';
import { LocationOn } from '../../ui/icons';
import { MapCanvas, Pin, type MapHandle } from './MapCanvas';
import { useMapConfig } from './useMapConfig';
import { usePlaceSearch } from './usePlaceSearch';
import styles from './Map.module.css';

export interface LocationDialogProps {
  title: string;
  initial: Position | null;
  /** Offers taking the position away. */
  canRemove: boolean;
  onClose: () => void;
  /** Closes when it answers true. */
  onSave: (position: Position | null) => Promise<boolean>;
}

const VIETNAM = { west: 102, south: 8, east: 110, north: 23.5 };
const NEAR = 14;
const written = ({ lat, lon }: Position) => `${lat.toFixed(5)}, ${lon.toFixed(5)}`;

/** Picks a place: by its name or coordinates, or by pressing it on the map. */
export default function LocationDialog({ title, initial, canRemove, onClose, onSave }: LocationDialogProps) {
  const { t } = useTranslation();
  const config = useMapConfig();
  const map = useRef<MapHandle>(null);
  const picker = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<Position | null>(initial);
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState(false);
  const { found, failed, isAsking, askOnline, clear } = usePlaceSearch(query.trim());

  const pick = (place: Position) => {
    setAt({ lat: place.lat, lon: place.lon });
    // The list goes away, and the focus with it.
    picker.current?.querySelector('input')?.focus();
    clear();
    map.current?.fly(place, NEAR);
  };
  const save = async (position: Position | null) => {
    setBusy(true);
    const ok = await onSave(position);
    setBusy(false);
    if (ok) onClose();
  };

  return (
    <Dialog
      isOpen
      size="lg"
      onOpenChange={(open) => !open && !busy && onClose()}
      title={title}
      actions={
        <>
          {canRemove ? (
            <Button variant="danger" isDisabled={busy} onPress={() => void save(null)}>
              {t('map.removePlace', 'Remove the place')}
            </Button>
          ) : null}
          <Button variant="ghost" isDisabled={busy} onPress={onClose}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" isPending={busy} isDisabled={!at} onPress={() => void save(at)}>
            {t('common.actions.save')}
          </Button>
        </>
      }
    >
      <div ref={picker} className={styles.picker}>
        <SearchField
          label={t('map.search', 'Find a place')}
          placeholder={t('map.searchPlaceholder', 'Name, address or latitude, longitude')}
          value={query}
          onChange={setQuery}
          autoFocus
        />
        {failed ? <Notice tone="danger" title={t('map.searchFailed', 'Could not search for places')} /> : null}
        {found ? <FoundPlaces found={found} onPick={pick} onAskOnline={config?.geocoder ? askOnline : undefined} isAsking={isAsking} /> : null}
        {config ? (
          <MapCanvas
            ref={map}
            className={styles.pickerMap}
            label={t('map.pickOnMap', 'Map: press the place')}
            config={config}
            start={initial ? { center: initial, zoom: NEAR } : VIETNAM}
            onPress={setAt}
          >
            {at ? (
              <Pin at={at} front>
                <MapPin label={t('map.picked', { at: written(at), defaultValue: 'Picked place: {{at}}' })} icon={<LocationOn fontSize="inherit" />} isSelected onPress={() => undefined} />
              </Pin>
            ) : null}
          </MapCanvas>
        ) : (
          <Skeleton height={320} label={t('map.loading', 'Loading the map')} />
        )}
        <p className={styles.hint} role="status">
          {at ? written(at) : t('map.pickHint', 'Press the place on the map, or find it by name.')}
        </p>
      </div>
    </Dialog>
  );
}

export interface FoundPlacesProps {
  found: FoundPlace[];
  onPick: (place: FoundPlace) => void;
  /** Sends the words to the geocoder; left out when the server has none. */
  onAskOnline?: () => void;
  isAsking?: boolean;
}

/** What a search found, to pick from. */
export function FoundPlaces({ found, onPick, onAskOnline, isAsking = false }: FoundPlacesProps) {
  const { t } = useTranslation();
  return (
    <>
      {found.length === 0 ? (
        <p className={styles.hint}>{t('map.noPlace', 'No place of this name is known')}</p>
      ) : (
        <ul className={styles.found} aria-label={t('map.found', 'Places found')}>
          {found.map((place) => (
            <li key={`${place.label} ${place.lat} ${place.lon}`}>
              <Button variant="ghost" className={styles.foundPlace} icon={<LocationOn fontSize="inherit" />} onPress={() => onPick(place)}>
                <TruncatedText>{place.label}</TruncatedText>
              </Button>
            </li>
          ))}
        </ul>
      )}
      {onAskOnline ? (
        <Button size="sm" isPending={isAsking} onPress={onAskOnline}>
          {t('map.askOnline', 'Find the exact address online')}
        </Button>
      ) : null}
    </>
  );
}
