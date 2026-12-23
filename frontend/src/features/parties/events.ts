import { useEffect, useRef } from 'react';

/** Dispatched on `window` whenever records, their facts or their documents change. */
export const PARTIES_CHANGED_EVENT = 'readur:parties-changed';

export function notifyPartiesChanged(): void {
  window.dispatchEvent(new CustomEvent(PARTIES_CHANGED_EVENT));
}

/** Calls `reload` on every change. */
export function useOnPartiesChanged(reload: () => void): void {
  const latest = useRef(reload);
  latest.current = reload;
  useEffect(() => {
    const onChanged = () => latest.current();
    window.addEventListener(PARTIES_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(PARTIES_CHANGED_EVENT, onChanged);
  }, []);
}
