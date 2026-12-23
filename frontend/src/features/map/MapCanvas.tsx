import {
  createContext,
  useContext,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import L from 'leaflet';
import 'leaflet/dist/leaflet.css';
import { mapService } from '../../services/api';
import { createPictureLoader } from '../../lib/pictureLoader';
import type { MapConfig, Position } from '../../types/generated';
import { IconButton } from '../../ui';
import { Add, Remove } from '../../ui/icons';
import styles from './Map.module.css';

export interface Bounds {
  west: number;
  south: number;
  east: number;
  north: number;
}

/** What part of the world is on screen. */
export interface MapView {
  center: Position;
  zoom: number;
  bounds: Bounds;
}

export interface MapHandle {
  fly: (to: Position, zoom?: number) => void;
  fit: (bounds: Bounds) => void;
}

export interface MapCanvasProps {
  /** Names the map for assistive tech. */
  label: string;
  config: MapConfig;
  /** Where it starts. */
  start: { center: Position; zoom: number } | Bounds;
  /** Called at the start and whenever another part is on screen. */
  onView?: (view: MapView) => void;
  /** Called with the place that was pressed, pins aside. */
  onPress?: (at: Position) => void;
  /** `Pin`s. */
  children?: ReactNode;
  className?: string;
  ref?: Ref<MapHandle>;
}

const CLOSE = 15;
const tiles = createPictureLoader({ maxInFlight: 8, cacheSize: 400 });
const MapContext = createContext<L.Map | null>(null);
const toLeaflet = (b: Bounds) => L.latLngBounds([b.south, b.west], [b.north, b.east]);

/** The background comes through the server, with the user's session, which an `img` cannot send. */
function background(maxZoom: number): L.GridLayer {
  const cancels = new WeakMap<HTMLElement, () => void>();
  const layer = new (L.GridLayer.extend({
    createTile({ x, y, z }: L.Coords, done: L.DoneCallback) {
      const tile = document.createElement('img');
      tile.alt = '';
      const show = (url: string | null) => {
        if (!url) {
          done(new Error('no tile'), tile);
          return;
        }
        tile.onload = () => done(undefined, tile);
        tile.src = url;
      };
      cancels.set(tile, tiles.request(`${z}/${x}/${y}`, () => mapService.tile(z, x, y), show));
      return tile;
    },
  }) as unknown as new (options: L.GridLayerOptions) => L.GridLayer)({ maxZoom, className: styles.tiles });
  layer.on('tileunload', (e: L.TileEvent) => cancels.get(e.tile)?.());
  return layer;
}

function viewOf(map: L.Map): MapView {
  const { lat, lng } = map.getCenter().wrap();
  const b = map.getBounds();
  const whole = b.getEast() - b.getWest() >= 360;
  const between = (v: number, most: number) => Math.min(most, Math.max(-most, v));
  return {
    center: { lat, lon: lng },
    zoom: map.getZoom(),
    bounds: {
      west: whole ? -180 : between(b.getWest(), 180),
      south: between(b.getSouth(), 90),
      east: whole ? 180 : between(b.getEast(), 180),
      north: between(b.getNorth(), 90),
    },
  };
}

/** A map to pan and zoom, with pins on it. */
export function MapCanvas({ label, config, start, onView, onPress, children, className, ref }: MapCanvasProps) {
  const { t } = useTranslation();
  const holder = useRef<HTMLDivElement>(null);
  const [map, setMap] = useState<L.Map | null>(null);
  const latest = useRef({ onView, onPress, start });
  latest.current = { onView, onPress, start };
  const { background: hasBackground, max_zoom: maxZoom } = config;

  useEffect(() => {
    if (!holder.current) return undefined;
    const calm = window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches ?? false;
    const made = L.map(holder.current, {
      zoomControl: false,
      attributionControl: false,
      worldCopyJump: true,
      minZoom: 2,
      maxZoom,
      zoomAnimation: !calm,
      fadeAnimation: !calm,
      inertia: !calm,
    });
    if (hasBackground) background(maxZoom).addTo(made);
    made.on('moveend', () => latest.current.onView?.(viewOf(made)));
    made.on('click', (e) => {
      const { lat, lng } = e.latlng.wrap();
      latest.current.onPress?.({ lat, lon: lng });
    });
    const from = latest.current.start;
    if ('center' in from) made.setView([from.center.lat, from.center.lon], from.zoom);
    else made.fitBounds(toLeaflet(from), { maxZoom: CLOSE, padding: [32, 32] });
    // The page may lay itself out after the map did.
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(() => made.invalidateSize()) : null;
    observer?.observe(holder.current);
    setMap(made);
    return () => {
      observer?.disconnect();
      // Leaflet 1.9 ends a running zoom a moment later, on a map that is gone by then.
      Object.assign(made, { _animatingZoom: false });
      made.remove();
      setMap(null);
    };
  }, [hasBackground, maxZoom]);

  useImperativeHandle(
    ref,
    () => ({
      fly: (to, zoom) => map?.flyTo([to.lat, to.lon], Math.max(map.getZoom(), zoom ?? CLOSE)),
      fit: (bounds) => map?.flyToBounds(toLeaflet(bounds), { maxZoom: Math.max(CLOSE, map.getZoom() + 2), padding: [48, 48] }),
    }),
    [map],
  );

  const isOsm = config.attribution.includes('OpenStreetMap');
  return (
    <div className={[styles.canvas, className].filter(Boolean).join(' ')} role="region" aria-label={label}>
      <div ref={holder} className={styles.leaflet} data-own-arrows="" />
      {map ? <MapContext.Provider value={map}>{children}</MapContext.Provider> : null}
      <div className={styles.zoom}>
        <IconButton variant="secondary" size="sm" label={t('map.zoomIn', 'Zoom in')} icon={<Add fontSize="small" />} onPress={() => map?.zoomIn()} />
        <IconButton variant="secondary" size="sm" label={t('map.zoomOut', 'Zoom out')} icon={<Remove fontSize="small" />} onPress={() => map?.zoomOut()} />
      </div>
      {hasBackground ? (
        <p className={styles.attribution}>
          {isOsm ? (
            <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noreferrer">
              {config.attribution}
            </a>
          ) : (
            config.attribution
          )}
        </p>
      ) : null}
    </div>
  );
}

export interface PinProps {
  at: Position;
  /** On which side of the place it lies, so what is at one place does not cover each other. */
  side?: 'middle' | 'above' | 'below';
  /** Over the other pins. */
  front?: boolean;
  children: ReactNode;
}

/** Keeps what is in it at a place on the map. */
export function Pin({ at, side = 'middle', front = false, children }: PinProps) {
  const map = useContext(MapContext);
  const [host] = useState(() => {
    const el = document.createElement('div');
    el.className = styles.pinHost;
    return el;
  });
  host.dataset.side = side;
  const { lat, lon } = at;
  useEffect(() => {
    if (!map) return undefined;
    // Pressing a pin is not pressing the map under it.
    L.DomEvent.disableClickPropagation(host);
    const marker = L.marker([lat, lon], {
      icon: L.divIcon({ html: host, className: styles.pin, iconSize: [0, 0] }),
      keyboard: false,
      interactive: false,
      zIndexOffset: front ? 1000 : 0,
    }).addTo(map);
    return () => {
      marker.remove();
    };
  }, [map, host, lat, lon, front]);
  return createPortal(children, host);
}
