import { UPLOADED, WATCHED } from './urlState';

/** `source_type` of documents picked up from the watch folder (they have no `source_id`). */
export const WATCH_SOURCE_TYPE = 'watch_folder';
/** `source_type` of documents uploaded through the app. */
export const UPLOAD_SOURCE_TYPE = 'direct_upload';

interface ApiSources {
  source_ids: string[] | null;
  source_types: string[] | null;
}

/**
 * The source filter as the API takes it. Uploads and the watch folder are source types, which
 * the API cannot mix with connection ids.
 */
export function apiSources(sources: readonly string[]): ApiSources {
  const kinds = [
    ...(sources.includes(UPLOADED) ? [UPLOAD_SOURCE_TYPE] : []),
    ...(sources.includes(WATCHED) ? [WATCH_SOURCE_TYPE] : []),
  ];
  const connections = sources.filter((s) => s !== UPLOADED && s !== WATCHED);
  if (kinds.length) return { source_ids: null, source_types: kinds };
  return { source_ids: connections.length ? connections : null, source_types: null };
}

/** The other way round. */
export function sourcesFrom({ source_ids, source_types }: ApiSources): string[] {
  if (source_types?.length) {
    return [
      ...(source_types.includes(UPLOAD_SOURCE_TYPE) ? [UPLOADED] : []),
      ...(source_types.includes(WATCH_SOURCE_TYPE) ? [WATCHED] : []),
    ];
  }
  return source_ids ?? [];
}
