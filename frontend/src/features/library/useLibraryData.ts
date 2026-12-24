import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { LABELS_CHANGED_EVENT, type LabelData } from '../labels';
import { DOCUMENTS_RESTORED_EVENT } from '../shell/documentEvents';
import {
  fetchLabels,
  fetchPaperFacets,
  fetchRows,
  fetchSources,
  listParams,
  searchParams,
  type LibraryRow,
  type LibrarySource,
  type PaperFacets,
  type RowsPage,
} from './data';
import { ocrState } from './format';
import { WATCH_SOURCE_TYPE } from './sources';
import { isSearch, type LibraryQuery } from './urlState';

export type RowsStatus = 'loading' | 'ready' | 'error';

/** How often the page re-reads its rows while one of them is still waiting for or in OCR. */
export const LIBRARY_OCR_POLL_MS = 10_000;

const inOcr = (row: Pick<LibraryRow, 'ocr_status'>) => {
  const state = ocrState(row.ocr_status);
  return state === 'pending' || state === 'processing';
};

const NO_PAPER: PaperFacets = { kinds: [], issuers: [], signers: [] };

/** Filter values: labels, connections, and what the papers in the library say of themselves. */
export function useFacets() {
  const [labels, setLabels] = useState<LabelData[]>([]);
  const [sources, setSources] = useState<LibrarySource[]>([]);
  const [paper, setPaper] = useState(NO_PAPER);

  useEffect(() => {
    let live = true;
    fetchLabels()
      .then((l) => live && setLabels(l))
      .catch(() => undefined);
    fetchSources()
      .then((s) => live && setSources(s))
      .catch(() => undefined);
    fetchPaperFacets()
      .then((p) => live && setPaper(p))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);

  // Labels made elsewhere (another page's "Save as collection", Settings) show up here too.
  useEffect(() => {
    let live = true;
    const refresh = () => {
      fetchLabels()
        .then((l) => live && setLabels(l))
        .catch(() => undefined);
    };
    window.addEventListener(LABELS_CHANGED_EVENT, refresh);
    return () => {
      live = false;
      window.removeEventListener(LABELS_CHANGED_EVENT, refresh);
    };
  }, []);

  const addLabel = useCallback(
    (label: LabelData) => setLabels((prev) => (prev.some((l) => l.id === label.id) ? prev : [...prev, label])),
    [],
  );

  return { labels, addLabel, sources, paper };
}

/**
 * The current page of rows for the query. A single-character query is not searched (the list
 * shows unsearched), and only the newest request may update the rows. A page past the end, from an
 * old link or after its last document was deleted, gives way to the last one through `toPage`.
 */
export function useRows(
  query: LibraryQuery,
  toPage: (page: number) => void,
  enabled = true,
) {
  const [rows, setRows] = useState<LibraryRow[]>([]);
  const [total, setTotal] = useState(0);
  const [status, setStatus] = useState<RowsStatus>('loading');
  const [reloadTick, setReloadTick] = useState(0);
  const latest = useRef(0);
  // Bumped by every load, poll and row patch: a poll's rows apply only if nothing happened since
  // it was sent, so a slow poll cannot bring back older rows or undo a change made in the drawer.
  const changes = useRef(0);

  // Everything that changes the request, as one comparable key.
  const requestKey = useMemo(
    () => JSON.stringify(isSearch(query) ? ['s', searchParams(query)] : ['l', listParams(query)]),
    [query],
  );

  const show = (page: RowsPage) => {
    const last = Math.max(1, Math.ceil(page.total / query.size));
    if (page.rows.length === 0 && query.page > last) {
      toPage(last);
      return;
    }
    setRows(page.rows);
    setTotal(page.total);
    setStatus('ready');
  };

  useEffect(() => {
    if (!enabled) return;
    const id = ++latest.current;
    changes.current += 1;
    setStatus('loading');
    fetchRows(query)
      .then((page) => {
        if (id === latest.current) show(page);
      })
      .catch(() => {
        if (id !== latest.current) return;
        setRows([]);
        setTotal(0);
        setStatus('error');
      });
    // requestKey captures query, which is all `show` depends on.
  }, [requestKey, enabled, reloadTick]);

  // While a row is pending or in OCR, re-read the same page in the background (no loading state)
  // so its status and OCR n/m progress move without a manual refresh.
  const polling = status === 'ready' && enabled && rows.some(inOcr);
  useEffect(() => {
    if (!polling) return undefined;
    const timer = window.setInterval(() => {
      if (typeof document !== 'undefined' && document.hidden) return;
      const id = ++changes.current;
      fetchRows(query)
        .then((page) => {
          if (id === changes.current) show(page);
        })
        .catch(() => undefined);
    }, LIBRARY_OCR_POLL_MS);
    return () => window.clearInterval(timer);
    // requestKey captures query, which is all `show` depends on.
  }, [polling, requestKey]);

  const reload = useCallback(() => setReloadTick((n) => n + 1), []);
  useEffect(() => {
    window.addEventListener(DOCUMENTS_RESTORED_EVENT, reload);
    return () => window.removeEventListener(DOCUMENTS_RESTORED_EVENT, reload);
  }, [reload]);
  const patchRow = useCallback((id: string, patch: Partial<LibraryRow>) => {
    changes.current += 1;
    setRows((prev) => prev.map((r) => (r.id === id ? { ...r, ...patch } : r)));
  }, []);

  return { rows, total, status, reload, patchRow };
}

/** A row's source as people know it: the connection's name, or "Upload". */
export function useSourceName(sources: readonly LibrarySource[]) {
  const { t } = useTranslation();
  const byId = useMemo(() => new Map(sources.map((s) => [s.id, s.name])), [sources]);
  return useCallback(
    (row: Pick<LibraryRow, 'source_id' | 'source_type'>) => {
      if (!row.source_id) {
        return row.source_type === WATCH_SOURCE_TYPE ? t('library.source.watch', 'Watch folder') : t('library.source.upload', 'Upload');
      }
      return byId.get(row.source_id) ?? row.source_type ?? t('library.source.unknown', 'Connection');
    },
    [byId, t],
  );
}
