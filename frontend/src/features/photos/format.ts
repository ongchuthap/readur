import type { Photo } from '../../types/generated';

/** The server sends the clock on the wall where it was taken, without a zone; it is shown as it is. */
export const dayOf = (taken: string): string => taken.slice(0, 10);

export const formatTaken = (taken: string, locale: string): string =>
  new Date(taken).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });

export const formatDay = (taken: string, locale: string): string =>
  new Date(taken).toLocaleDateString(locale, { dateStyle: 'medium' });

/** "IMG_1001.jpg, 3 May 2025, Huế": what a photo is, for whoever cannot see it. */
export const describePhoto = (photo: Photo, locale: string): string =>
  [photo.name, formatDay(photo.taken_at, locale), photo.place].filter(Boolean).join(', ');

/** The places photos were taken at, most frequent first, at most three. Several are named without their province. */
export function placesOf(photos: readonly Photo[]): string {
  const counts = new Map<string, number>();
  for (const { place } of photos) if (place) counts.set(place, (counts.get(place) ?? 0) + 1);
  const top = [...counts].sort((a, b) => b[1] - a[1]).slice(0, 3).map(([place]) => place);
  return top.length > 1 ? [...new Set(top.map((place) => place.split(',')[0]))].join(', ') : (top[0] ?? '');
}
