export type PictureWaiter = (url: string | null) => void;

export interface PictureLoader {
  /** The object URL kept for `key`, if any (marks it recently used). */
  cached(key: string): string | null;
  /** True when it is known that there is no picture for `key`. */
  hasNone(key: string): boolean;
  /**
   * Asks for a picture. `load` answers an object URL, or null when there is none; `done` gets
   * the same, or null when loading failed. Returns a cancel function: cancelling before the
   * request starts removes it from the queue.
   */
  request(key: string, load: () => Promise<string | null>, done: PictureWaiter): () => void;
  /** Forgets every picture and queued request. */
  reset(): void;
}

/**
 * Loads pictures for long lists: a few requests at a time, each picture once, and the last
 * `cacheSize` kept as object URLs, so one that scrolls back into view is not fetched again.
 */
export function createPictureLoader({ maxInFlight, cacheSize }: { maxInFlight: number; cacheSize: number }): PictureLoader {
  const cache = new Map<string, string>();
  const none = new Set<string>();
  const waiters = new Map<string, Set<PictureWaiter>>();
  const queue: { key: string; load: () => Promise<string | null> }[] = [];
  let active = 0;
  // Bumped by reset so requests from before a reset cannot touch the new state.
  let generation = 0;

  const remember = (key: string, url: string) => {
    cache.delete(key);
    cache.set(key, url);
    while (cache.size > cacheSize) {
      const [oldest, oldUrl] = cache.entries().next().value as [string, string];
      cache.delete(oldest);
      URL.revokeObjectURL(oldUrl);
    }
  };

  const pump = () => {
    while (active < maxInFlight && queue.length > 0) {
      const { key, load } = queue.shift()!;
      const mine = generation;
      active += 1;
      load()
        .then((url) => {
          if (mine !== generation) {
            if (url) URL.revokeObjectURL(url);
            return null;
          }
          if (url) remember(key, url);
          else if (none.size < cacheSize) none.add(key);
          return url;
        })
        .catch(() => null)
        .then((url) => {
          if (mine !== generation) return;
          active -= 1;
          const list = waiters.get(key);
          waiters.delete(key);
          list?.forEach((w) => w(url));
          pump();
        });
    }
  };

  const cached = (key: string) => {
    const url = cache.get(key);
    if (url === undefined) return null;
    remember(key, url);
    return url;
  };

  return {
    cached,
    hasNone: (key) => none.has(key),
    request(key, load, done) {
      const hit = cached(key);
      if (hit || none.has(key)) {
        done(hit);
        return () => undefined;
      }
      let list = waiters.get(key);
      if (!list) {
        list = new Set();
        waiters.set(key, list);
        queue.push({ key, load });
      }
      list.add(done);
      pump();
      return () => {
        const current = waiters.get(key);
        if (!current) return;
        current.delete(done);
        if (current.size === 0) {
          const queued = queue.findIndex((q) => q.key === key);
          if (queued !== -1) {
            queue.splice(queued, 1);
            waiters.delete(key);
          }
        }
      };
    },
    reset() {
      cache.forEach((url) => URL.revokeObjectURL(url));
      cache.clear();
      none.clear();
      waiters.clear();
      queue.length = 0;
      active = 0;
      generation += 1;
    },
  };
}
