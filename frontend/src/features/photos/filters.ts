import { useCallback, useMemo } from 'react';
import { useSearchParams } from 'react-router-dom';
import type { PhotoFilter } from '../../services/api';

/** The filter as the URL has it, so a page of photos can be linked to and gone back to. */
export interface UrlFilter {
  q?: string;
  /** Record id of a person. */
  person?: string;
  /** Group of faces nobody has named. */
  face?: string;
  album?: string;
  /** YYYY-MM-DD: photos up to this day, for jumping to a month. */
  until?: string;
  bounds?: string;
  favorites?: '1';
  papers?: '1';
  /** 0: photos without a position. */
  located?: '0';
}

const KEYS = ['q', 'person', 'face', 'album', 'until', 'bounds', 'favorites', 'papers', 'located'] as const;

export const toApi = (url: UrlFilter): PhotoFilter => ({
  query: url.q,
  party_id: url.person,
  face_group_id: url.face,
  album_id: url.album,
  to: url.until,
  bounds: url.bounds,
  favorite: url.favorites ? true : undefined,
  papers: url.papers ? true : undefined,
  located: url.located ? false : undefined,
});

/** A link to the photos a filter keeps. */
export function photosHref(filter: UrlFilter): string {
  const params = new URLSearchParams();
  for (const key of KEYS) if (filter[key]) params.set(key, filter[key]);
  const search = params.toString();
  return `/photos${search ? `?${search}` : ''}`;
}

export function useUrlFilter(): { filter: UrlFilter; change: (change: UrlFilter, options?: { replace?: boolean }) => void } {
  const [params, setParams] = useSearchParams();
  const search = params.toString();
  const filter = useMemo(() => {
    const now = new URLSearchParams(search);
    return Object.fromEntries(KEYS.flatMap((k) => (now.get(k) ? [[k, now.get(k)]] : []))) as UrlFilter;
  }, [search]);
  const change = useCallback(
    (next: UrlFilter, options?: { replace?: boolean }) =>
      setParams((prev) => {
        const params = new URLSearchParams(prev);
        for (const [key, value] of Object.entries(next)) {
          if (value) params.set(key, value);
          else params.delete(key);
        }
        return params;
      }, options),
    [setParams],
  );
  return { filter, change };
}
