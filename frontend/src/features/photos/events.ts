import { useEffect, useRef } from 'react';

/** Dispatched on `window` whenever photos, or who is in them, change. */
export const PHOTOS_CHANGED_EVENT = 'readur:photos-changed';

export function notifyPhotosChanged(): void {
  window.dispatchEvent(new CustomEvent(PHOTOS_CHANGED_EVENT));
}

/** Calls `reload` on every change. */
export function useOnPhotosChanged(reload: () => void): void {
  const latest = useRef(reload);
  latest.current = reload;
  useEffect(() => {
    const onChanged = () => latest.current();
    window.addEventListener(PHOTOS_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(PHOTOS_CHANGED_EVENT, onChanged);
  }, []);
}
