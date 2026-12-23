import { useCallback, useEffect, useRef, useState } from 'react';
import { useOnPartiesChanged } from './events';

export interface Loaded<T> {
  data: T | null;
  failed: boolean;
  reload: () => void;
}

/**
 * What `load` answers, loaded again when `key` changes or any record does. An answer to an
 * older request is dropped; a failed reload keeps what was there.
 */
export function useLoaded<T>(key: string | null, load: () => Promise<{ data: T }>): Loaded<T> {
  const [state, setState] = useState<{ key: string | null; data: T | null; failed: boolean }>({
    key: null,
    data: null,
    failed: false,
  });
  const latest = useRef(load);
  latest.current = load;
  const request = useRef(0);

  const reload = useCallback(() => {
    if (key === null) return;
    const mine = ++request.current;
    latest
      .current()
      .then((res) => mine === request.current && setState({ key, data: res.data, failed: false }))
      .catch(
        () =>
          mine === request.current &&
          setState((s) => ({ key, data: s.key === key ? s.data : null, failed: true })),
      );
  }, [key]);

  useEffect(() => {
    reload();
    return () => {
      request.current += 1;
    };
  }, [reload]);
  useOnPartiesChanged(reload);

  return { data: state.key === key ? state.data : null, failed: state.key === key && state.failed, reload };
}
