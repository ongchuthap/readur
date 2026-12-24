import { createPictureLoader, type PictureWaiter } from '../../lib/pictureLoader';

/** Shared, throttled thumbnail loading for long lists: see `lib/pictureLoader.ts`. */
export const MAX_IN_FLIGHT = 4;
export const CACHE_SIZE = 200;

type Fetcher = (documentId: string) => Promise<{ data: BlobPart }>;

/**
 * The flat squares the server returns instead of a preview (PDF red, TXT green, DOC blue, other
 * grey). Real previews are never one of these solid colours.
 */
const PLACEHOLDER_COLOURS: readonly [number, number, number][] = [
  [220, 38, 27],
  [34, 139, 34],
  [41, 128, 185],
  [108, 117, 125],
];
/** JPEG noise allowance per channel. */
const TOLERANCE = 16;
const SAMPLE = 12;

/** True when every sampled RGBA pixel is the same known placeholder colour. */
export function isPlaceholderPixels(data: ArrayLike<number>): boolean {
  if (data.length < 4) return false;
  return PLACEHOLDER_COLOURS.some((c) => {
    for (let i = 0; i < data.length; i += 4) {
      if (
        Math.abs(data[i] - c[0]) > TOLERANCE ||
        Math.abs(data[i + 1] - c[1]) > TOLERANCE ||
        Math.abs(data[i + 2] - c[2]) > TOLERANCE
      ) {
        return false;
      }
    }
    return true;
  });
}

/**
 * Whether an image blob is one of the server's flat placeholder squares. Where images cannot be
 * decoded (tests, very old browsers) it is taken as a real thumbnail.
 */
export async function isPlaceholderImage(blob: Blob): Promise<boolean> {
  if (typeof createImageBitmap !== 'function' || typeof document === 'undefined') return false;
  try {
    const bitmap = await createImageBitmap(blob);
    const canvas = document.createElement('canvas');
    canvas.width = SAMPLE;
    canvas.height = SAMPLE;
    const ctx = canvas.getContext('2d');
    if (!ctx) return false;
    ctx.drawImage(bitmap, 0, 0, SAMPLE, SAMPLE);
    bitmap.close?.();
    return isPlaceholderPixels(ctx.getImageData(0, 0, SAMPLE, SAMPLE).data);
  } catch {
    return false;
  }
}

/**
 * Fetch one thumbnail and turn it into an object URL (owned by the caller), or null when the
 * server only has a placeholder square. Rejects when the request fails.
 */
export async function loadThumbnail(id: string, fetcher: Fetcher): Promise<string | null> {
  const res = await fetcher(id);
  const blob = new Blob([res.data]);
  if (await isPlaceholderImage(blob)) return null;
  return URL.createObjectURL(blob);
}

const loader = createPictureLoader({ maxInFlight: MAX_IN_FLIGHT, cacheSize: CACHE_SIZE });

/** The cached thumbnail URL for a document, if any (marks it recently used). */
export const cachedThumbnail = loader.cached;

/** True when the document is known to have only a placeholder, not a real thumbnail. */
export const hasNoThumbnail = loader.hasNone;

/**
 * Ask for a document's thumbnail. `done` gets the object URL, or null when there is none.
 * Returns a cancel function; cancelling before the request starts removes it from the queue.
 */
export const requestThumbnail = (id: string, fetcher: Fetcher, done: PictureWaiter): (() => void) =>
  loader.request(id, () => loadThumbnail(id, fetcher), done);

/** The larger picture for cards, kept apart from the small thumbnail of the same document. */
const pageKey = (id: string) => `${id}:page`;
export const cachedPage = (id: string) => loader.cached(pageKey(id));
export const hasNoPage = (id: string) => loader.hasNone(pageKey(id));
export const requestPage = (id: string, fetcher: Fetcher, done: PictureWaiter): (() => void) =>
  loader.request(
    pageKey(id),
    async () => URL.createObjectURL(new Blob([(await fetcher(id)).data])),
    done,
  );

/** Tests only: forget every cached thumbnail and queued request. */
export const resetThumbnailLoader = loader.reset;
