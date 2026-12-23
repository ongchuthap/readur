import { useCallback, useEffect, useRef, useState } from 'react';
import { photoService, type PhotoFilter } from '../../services/api';
import type { Photo } from '../../types/generated';
import { useOnPhotosChanged } from './events';

const PAGE = 100;
/** The most the server gives at once. */
const MOST = 500;

export interface PhotoList {
  photos: Photo[];
  /** Null until the first page is there. */
  loaded: boolean;
  failed: boolean;
  hasMore: boolean;
  loadMore: () => void;
  reload: () => void;
}

interface State {
  key: string;
  photos: Photo[];
  next: string | null;
  loaded: boolean;
  failed: boolean;
}

const nothing = (key: string): State => ({ key, photos: [], next: null, loaded: false, failed: false });

/**
 * The photos a filter keeps, a page at a time. After a change as many as were there are loaded
 * again, so the page keeps its place.
 */
export function usePhotos(filter: PhotoFilter): PhotoList {
  const key = JSON.stringify(filter);
  const [state, setState] = useState<State>(() => nothing(key));
  const current = useRef(state);
  current.current = state;
  /** Bumped by every request that replaces the list, so late answers are dropped. */
  const turn = useRef(0);
  const adding = useRef(false);

  const load = useCallback(
    async (count: number) => {
      const mine = ++turn.current;
      adding.current = false;
      try {
        const photos: Photo[] = [];
        let next: string | null = null;
        do {
          const { data } = await photoService.list(JSON.parse(key) as PhotoFilter, {
            limit: Math.min(MOST, count - photos.length),
            cursor: next ?? undefined,
          });
          photos.push(...data.photos);
          next = data.next;
        } while (next && photos.length < count);
        if (mine === turn.current) setState({ key, photos, next, loaded: true, failed: false });
      } catch {
        if (mine === turn.current) setState((s) => ({ ...(s.key === key ? s : nothing(key)), failed: true }));
      }
    },
    [key],
  );

  useEffect(() => {
    void load(PAGE);
    return () => {
      turn.current += 1;
    };
  }, [load]);

  const reload = useCallback(() => void load(Math.max(PAGE, current.current.photos.length)), [load]);
  useOnPhotosChanged(reload);

  const loadMore = useCallback(() => {
    const { next, key: loadedKey } = current.current;
    if (!next || adding.current || loadedKey !== key) return;
    adding.current = true;
    const mine = turn.current;
    photoService
      .list(JSON.parse(key) as PhotoFilter, { limit: PAGE, cursor: next })
      .then(({ data }) => {
        if (mine !== turn.current) return;
        setState((s) => ({ ...s, photos: [...s.photos, ...data.photos], next: data.next, failed: false }));
      })
      .catch(() => mine === turn.current && setState((s) => ({ ...s, failed: true })))
      .finally(() => {
        if (mine === turn.current) adding.current = false;
      });
  }, [key]);

  const shown = state.key === key ? state : nothing(key);
  return { photos: shown.photos, loaded: shown.loaded, failed: shown.failed, hasMore: shown.next !== null, loadMore, reload };
}
