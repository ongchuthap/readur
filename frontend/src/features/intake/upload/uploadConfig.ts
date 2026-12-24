import type { Accept } from 'react-dropzone';
import { mimeTypeOf, UPLOAD_EXTENSIONS } from '../../../lib/readableTypes';

/** What the server takes from this user. */
export interface UploadLimits {
  maxFileSizeMb: number;
  /** Lower case, without the dot. */
  extensions: string[];
}

/** Until the server has answered, or when it cannot be asked. It checks every file itself anyway. */
export const DEFAULT_LIMITS: UploadLimits = { maxFileSizeMb: 50, extensions: UPLOAD_EXTENSIONS };

/** Uploads running at once; the rest wait in the queue. */
export const MAX_CONCURRENT_UPLOADS = 3;

/** Rejected files named in the notice; the rest are counted. */
export const REJECTIONS_SHOWN = 5;

/**
 * The types for the drop area. Browsers often give a file no type, or the wrong one (HEIC,
 * Markdown), so the extension alone is enough.
 */
export function acceptFor(extensions: readonly string[]): Accept {
  const accept: Record<string, string[]> = {};
  for (const extension of extensions) {
    const type = mimeTypeOf(extension) ?? 'application/octet-stream';
    (accept[type] ??= []).push(`.${extension}`);
  }
  return accept;
}
