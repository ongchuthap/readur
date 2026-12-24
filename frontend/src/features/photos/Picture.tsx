import { useEffect, useRef, useState } from 'react';
import { faceService, photoService } from '../../services/api';
import { createPictureLoader } from '../../lib/pictureLoader';
import styles from './Photos.module.css';

/** Small pictures: thumbnails and faces. A screen shows a hundred. */
export const smallPictures = createPictureLoader({ maxInFlight: 8, cacheSize: 600 });
/** Those that fill the window; a few, for going back and forth. */
export const largePictures = createPictureLoader({ maxInFlight: 2, cacheSize: 8 });

/** How far outside the window pictures are loaded already. */
const MARGIN = '600px';

export type PictureOf = { photo: string } | { face: string };

const keyOf = (of: PictureOf) => ('photo' in of ? `photo ${of.photo}` : `face ${of.face}`);
const load = (of: PictureOf) => ('photo' in of ? photoService.image(of.photo, 'thumb') : faceService.image(of.face));

/** A face from the server once it is there, for an `Avatar`. */
export function useFace(faceId: string | null | undefined): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    setUrl(null);
    if (!faceId) return undefined;
    return smallPictures.request(keyOf({ face: faceId }), () => faceService.image(faceId), setUrl);
  }, [faceId]);
  return url;
}

/**
 * A photo's thumbnail or a face, loaded when it comes near the window. It fills its box; what
 * it shows is said by whatever holds it.
 */
export function Picture({ of }: { of: PictureOf }) {
  const holder = useRef<HTMLSpanElement>(null);
  const key = keyOf(of);
  const [near, setNear] = useState(false);
  const [url, setUrl] = useState<string | null>(() => smallPictures.cached(key));
  const latest = useRef(of);
  latest.current = of;

  useEffect(() => {
    const el = holder.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      setNear(true);
      return undefined;
    }
    // One report can hold several crossings; the last is where it is now.
    const moved = (entries: IntersectionObserverEntry[]) => setNear(entries[entries.length - 1].isIntersecting);
    const observer = new IntersectionObserver(moved, { rootMargin: MARGIN });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!near) return undefined;
    setUrl(smallPictures.cached(key));
    return smallPictures.request(key, () => load(latest.current), setUrl);
  }, [near, key]);

  return (
    <span ref={holder} className={styles.picture} data-loaded={url ? '' : undefined}>
      {near && url ? <img src={url} alt="" draggable={false} /> : null}
    </span>
  );
}
