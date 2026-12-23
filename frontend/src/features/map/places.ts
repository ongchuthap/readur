import type { MapPlace, PhotoCluster, Position } from '../../types/generated';
import type { Bounds } from './MapCanvas';

/** Addresses close together at one size of the map; `kind` when they are all of one. */
export interface PlaceCluster {
  key: string;
  at: Position;
  places: MapPlace[];
  kind: MapPlace['party']['kind'] | null;
}

const TILE = 256;
/** How far apart pins have to be to be two. */
const APART = 44;

/** Where a position is on the whole world drawn at `zoom`, in pixels (Web Mercator). */
export function toPixels({ lat, lon }: Position, zoom: number): [number, number] {
  const world = TILE * 2 ** zoom;
  const s = Math.min(0.9999, Math.max(-0.9999, Math.sin((lat * Math.PI) / 180)));
  return [(lon / 360 + 0.5) * world, (0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI)) * world];
}

/** One pin for the addresses that would lie over each other. */
export function clusterPlaces(places: readonly MapPlace[], zoom: number): PlaceCluster[] {
  const clusters: (PlaceCluster & { px: [number, number] })[] = [];
  for (const place of places) {
    const px = toPixels(place, zoom);
    const near = clusters.find((c) => Math.hypot(c.px[0] - px[0], c.px[1] - px[1]) < APART);
    if (near) {
      near.places.push(place);
      if (near.kind !== place.party.kind) near.kind = null;
    } else {
      clusters.push({ key: place.fact_id, at: { lat: place.lat, lon: place.lon }, places: [place], kind: place.party.kind, px });
    }
  }
  return clusters.map(({ px: _px, ...cluster }) => cluster);
}

/** The corners around everything, or null when there is nothing. */
export function boundsOf(places: readonly Position[], clusters: readonly PhotoCluster[] = []): Bounds | null {
  const all: Bounds[] = [
    ...places.map(({ lat, lon }) => ({ west: lon, east: lon, south: lat, north: lat })),
    ...clusters,
  ];
  if (all.length === 0) return null;
  return all.reduce((a, b) => ({
    west: Math.min(a.west, b.west),
    south: Math.min(a.south, b.south),
    east: Math.max(a.east, b.east),
    north: Math.max(a.north, b.north),
  }), all[0]);
}

/** "west,south,east,north" as the server and the photo library's URL take it, a little wider so the edge is in. */
export function boundsParam({ west, south, east, north }: Bounds): string {
  const EDGE = 0.00002;
  const between = (v: number, most: number) => Math.min(most, Math.max(-most, v)).toFixed(6);
  return [between(west - EDGE, 180), between(south - EDGE, 90), between(east + EDGE, 180), between(north + EDGE, 90)].join(',');
}

/** "21.03,105.85,12" from the URL. */
export function parseAt(raw: string | null): { center: Position; zoom: number } | null {
  const [lat, lon, zoom] = (raw ?? '').split(',').map(Number);
  if (![lat, lon, zoom].every(Number.isFinite) || Math.abs(lat) > 90 || Math.abs(lon) > 180) return null;
  return { center: { lat, lon }, zoom: Math.min(22, Math.max(0, zoom)) };
}
