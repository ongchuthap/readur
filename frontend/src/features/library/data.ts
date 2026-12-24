import api, { documentService, searchService } from '../../services/api';
import type { DocumentListParams, EnhancedSearchParams } from '../../services/api';
import { labelService } from '../../services/api/labels';
import type {
  DocumentGlance,
  DocumentResponse,
  EnhancedDocumentResponse,
  FacetItem,
  MonthCount,
  SearchSnippet,
} from '../../types/generated';
import { toLabelData, type LabelData } from '../labels';
import { dayBoundary } from './format';
import { apiSources } from './sources';
import { isSearch, type LibraryQuery } from './urlState';

/** One board row: the fields shared by the list and search responses. */
export interface LibraryRow {
  id: string;
  filename: string;
  original_filename: string;
  file_size: number;
  mime_type: string;
  labels: LabelData[];
  created_at: string;
  updated_at: string;
  source_id: string | null;
  source_type: string | null;
  has_ocr_text: boolean;
  ocr_status: string | null;
  ocr_confidence: number | null;
  ocr_progress_current?: number;
  ocr_progress_total?: number;
  glance?: DocumentGlance;
  snippets?: SearchSnippet[];
}

export interface LibrarySource {
  id: string;
  name: string;
  source_type: string;
}

export interface RowsPage {
  rows: LibraryRow[];
  total: number;
}

export function toRow(doc: DocumentResponse | EnhancedDocumentResponse): LibraryRow {
  return {
    id: doc.id,
    filename: doc.filename,
    original_filename: doc.original_filename,
    file_size: doc.file_size,
    mime_type: doc.mime_type,
    labels: (doc.labels ?? []).map(toLabelData),
    created_at: doc.created_at,
    updated_at: doc.updated_at,
    source_id: doc.source_id ?? null,
    source_type: doc.source_type ?? null,
    has_ocr_text: doc.has_ocr_text,
    ocr_status: doc.ocr_status,
    ocr_confidence: doc.ocr_confidence,
    ocr_progress_current: doc.ocr_progress_current,
    ocr_progress_total: doc.ocr_progress_total,
    glance: doc.glance,
    snippets: 'snippets' in doc ? doc.snippets : undefined,
  };
}

export const displayName = (row: Pick<LibraryRow, 'original_filename' | 'filename'>) =>
  row.original_filename || row.filename;

/** Filters shared by the list and search requests. */
function filterParams(query: LibraryQuery) {
  const { source_ids, source_types } = apiSources(query.sources);
  const from = query.from ? dayBoundary(query.from, 'start') : null;
  // An end before the start is rejected by the API; the Added panel flags it, so ignore it here.
  const inverted = Boolean(query.from && query.to && query.from > query.to);
  const to = query.to && !inverted ? dayBoundary(query.to, 'end') : null;
  return {
    limit: query.size,
    offset: (query.page - 1) * query.size,
    ocr_status: query.status ?? undefined,
    file_types: query.types.length ? query.types : undefined,
    label_ids: query.labels.length ? query.labels : undefined,
    group_ids: query.group ? [query.group] : undefined,
    source_ids: source_ids ?? undefined,
    source_types: source_types ?? undefined,
    created_from: from ?? undefined,
    created_to: to ?? undefined,
    added_within_days: query.addedWithin ?? undefined,
    ...paperParams(query),
  };
}

/** The filters on what the paper says of itself, and on its name. */
function paperParams(query: LibraryQuery) {
  const inverted = Boolean(query.datedFrom && query.datedTo && query.datedFrom > query.datedTo);
  return {
    document_types: query.kinds.length ? query.kinds : undefined,
    correspondents: query.issuers.length ? query.issuers : undefined,
    signers: query.signers.length ? query.signers : undefined,
    document_number: query.number ?? undefined,
    name: query.name ?? undefined,
    dated_from: query.datedFrom ?? undefined,
    dated_to: inverted ? undefined : (query.datedTo ?? undefined),
    dated_within_days: query.datedWithin ?? undefined,
    due_within_days: query.dueWithin ?? undefined,
  };
}

export function listParams(query: LibraryQuery): DocumentListParams {
  return { ...filterParams(query), sort_by: query.sort, sort_order: query.order };
}

export function searchParams(query: LibraryQuery): EnhancedSearchParams {
  return {
    ...filterParams(query),
    query: query.q.trim(),
    include_snippets: true,
    search_mode: query.mode ?? undefined,
    // Newest first unless the user asked for the best matches first.
    ...(query.relevance ? {} : { sort_by: query.sort, sort_order: query.order }),
  };
}

/**
 * Params for the month histogram: the same search and filters, but every date, so the chart keeps
 * showing the whole spread of matches while a month is picked.
 */
export function timelineParams(query: LibraryQuery): EnhancedSearchParams {
  const filters = filterParams(query);
  return {
    query: query.q.trim(),
    search_mode: query.mode ?? undefined,
    ocr_status: filters.ocr_status,
    file_types: filters.file_types,
    label_ids: filters.label_ids,
    group_ids: filters.group_ids,
    source_ids: filters.source_ids,
    source_types: filters.source_types,
    ...paperParams(query),
  };
}

export async function fetchTimeline(query: LibraryQuery): Promise<MonthCount[]> {
  const res = await searchService.getTimeline(timelineParams(query));
  return Array.isArray(res.data) ? res.data : [];
}

/** The API returns at most this many results per request. */
const ID_PAGE = 1000;

/** The ids of every match of the search (not just the current page), for acting on all of them. */
export async function fetchAllMatchIds(query: LibraryQuery, total: number): Promise<string[]> {
  const base = searchParams(query);
  const ids: string[] = [];
  for (let offset = 0; offset < total; offset += ID_PAGE) {
    const res = await searchService.enhancedSearch({
      ...base,
      include_snippets: false,
      limit: ID_PAGE,
      offset,
    });
    const docs = res.data.documents ?? [];
    ids.push(...docs.map((d) => d.id));
    if (docs.length < ID_PAGE) break;
  }
  return Array.from(new Set(ids));
}

export async function fetchRows(query: LibraryQuery): Promise<RowsPage> {
  if (isSearch(query)) {
    const res = await searchService.enhancedSearch(searchParams(query));
    return { rows: (res.data.documents ?? []).map(toRow), total: res.data.total ?? 0 };
  }
  const res = await documentService.listFiltered(listParams(query));
  return { rows: (res.data.documents ?? []).map(toRow), total: res.data.pagination?.total ?? 0 };
}

export async function fetchLabels(): Promise<LabelData[]> {
  const res = await labelService.list(false);
  return Array.isArray(res.data) ? res.data.map(toLabelData) : [];
}

export async function fetchSources(): Promise<LibrarySource[]> {
  const res = await api.get('/sources');
  const data = res.data as unknown;
  const items = Array.isArray(data)
    ? data
    : ((data as { sources?: unknown[] } | null)?.sources ?? []);
  return (items as LibrarySource[]).filter((s) => s && typeof s.id === 'string');
}

/** What the papers in the library say of themselves, with how many say so. */
export interface PaperFacets {
  kinds: FacetItem[];
  issuers: FacetItem[];
  signers: FacetItem[];
}

export async function fetchPaperFacets(): Promise<PaperFacets> {
  const { data } = await documentService.getFacets();
  return {
    kinds: data?.document_types ?? [],
    issuers: data?.correspondents ?? [],
    signers: data?.signers ?? [],
  };
}
