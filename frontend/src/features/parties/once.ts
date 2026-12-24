import { useEffect, useState } from 'react';

/** Something that stays the same for a whole visit: asked for once, and again only after a failure. */
export function once<T>(load: () => Promise<{ data: T }>) {
  let pending: Promise<T> | null = null;
  const get = () => {
    pending ??= load()
      .then((res) => res.data)
      .catch((err) => {
        pending = null;
        throw err;
      });
    return pending;
  };

  /** Null until loaded. */
  function useIt(): T | null {
    const [data, setData] = useState<T | null>(null);
    useEffect(() => {
      let live = true;
      get()
        .then((loaded) => live && setData(loaded))
        .catch(() => undefined);
      return () => {
        live = false;
      };
    }, []);
    return data;
  }

  const forget = () => {
    pending = null;
  };
  return { use: useIt, forget };
}
