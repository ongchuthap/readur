import type { SavedFilter, SavedQuery } from '../../services/api';
import { dayBoundary, isoDay } from '../library/format';
import {
  DEFAULT_ORDER,
  DEFAULT_SORT,
  SORT_FIELDS,
  hasFilters,
  isSearch,
  parseQuery,
  toParams,
  type LibraryQuery,
  type OcrStatus,
  type SortField,
} from '../library/urlState';
import { apiSources, sourcesFrom } from '../library/sources';

const orNull = <T,>(items: T[]): T[] | null => (items.length ? items : null);

/** What the Library shows, as the server keeps it. The page and its size are not part of it. */
export function toSaved(query: LibraryQuery): SavedQuery {
  return {
    text: isSearch(query) ? query.q.trim() : '',
    search_mode: query.mode ?? undefined,
    sort_by: query.sortExplicit ? query.sort : undefined,
    sort_order: query.sortExplicit ? query.order : undefined,
    filters: {
      ocr_status: query.status,
      mime_types: null,
      file_types: orNull(query.types),
      label_ids: orNull(query.labels),
      group_ids: query.group ? [query.group] : null,
      tags: null,
      ...apiSources(query.sources),
      created_from: query.from ? (dayBoundary(query.from, 'start')?.toISOString() ?? null) : null,
      created_to: query.to ? (dayBoundary(query.to, 'end')?.toISOString() ?? null) : null,
      added_within_days: query.addedWithin,
      document_types: orNull(query.kinds),
      correspondents: orNull(query.issuers),
      signers: orNull(query.signers),
      document_number: query.number,
      name: query.name,
      dated_from: query.datedFrom,
      dated_to: query.datedTo,
      dated_within_days: query.datedWithin,
      due_within_days: query.dueWithin,
    },
  };
}

const day = (instant: string | null | undefined) => (instant ? isoDay(new Date(instant)) : null);

export function fromSaved({ text, search_mode, sort_by, sort_order, filters }: SavedQuery): LibraryQuery {
  const sort = SORT_FIELDS.find((field) => field === sort_by);
  return {
    ...parseQuery(new URLSearchParams()),
    q: text ?? '',
    mode: search_mode ?? null,
    sort: sort ?? (DEFAULT_SORT as SortField),
    order: sort_order ?? DEFAULT_ORDER,
    sortExplicit: sort !== undefined,
    status: (filters.ocr_status as OcrStatus | null) ?? null,
    types: filters.file_types ?? [],
    labels: filters.label_ids ?? [],
    group: filters.group_ids?.[0] ?? null,
    sources: sourcesFrom(filters),
    from: day(filters.created_from),
    to: day(filters.created_to),
    addedWithin: filters.added_within_days ?? null,
    kinds: filters.document_types ?? [],
    issuers: filters.correspondents ?? [],
    signers: filters.signers ?? [],
    number: filters.document_number ?? null,
    name: filters.name ?? null,
    datedFrom: filters.dated_from ?? null,
    datedTo: filters.dated_to ?? null,
    datedWithin: filters.dated_within_days ?? null,
    dueWithin: filters.due_within_days ?? null,
  };
}

/** Where the documents of a saved query are shown: words are searched for on the Search page. */
export function savedQueryPath(query: SavedQuery): string {
  const opened = fromSaved(query);
  return `${isSearch(opened) ? '/search' : '/documents'}?${toParams(opened)}`;
}

/** Where a rule for the documents of a saved query is made. */
export function newRulePath(query: SavedQuery): string {
  const params = toParams(fromSaved(query));
  params.set('new', '1');
  return `/settings/rules?${params}`;
}

export const savedFilterPath = ({ query }: SavedFilter): string => savedQueryPath(query);

/** The same text for two queries that find the same documents in the same order. */
function fingerprint(query: LibraryQuery): string {
  const sorted = Object.entries(fromSaved(toSaved(query))).map(([key, value]) => [
    key,
    Array.isArray(value) ? [...value].sort() : value,
  ]);
  return JSON.stringify(Object.fromEntries(sorted));
}

/** The saved filter whose documents are on screen, if any. */
export function currentFilter(query: LibraryQuery, filters: readonly SavedFilter[] | null): SavedFilter | null {
  const shown = fingerprint(query);
  return filters?.find((f) => fingerprint(fromSaved(f.query)) === shown) ?? null;
}

/** Worth keeping: more than the list of one group. */
export const isSavable = (query: LibraryQuery) => isSearch(query) || hasFilters({ ...query, group: null });
