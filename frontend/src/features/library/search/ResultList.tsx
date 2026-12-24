import { useId, useMemo, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { documentTitle } from '../../../lib/documentTitle';
import { Checkbox, Skeleton } from '../../../ui';
import { useAcknowledgeOnLeave } from '../../board/litStore';
import { DocumentThumbnail } from '../../document/DocumentThumbnail';
import { tileMeta } from '../../document/DocumentTile';
import { Label } from '../../labels';
import { ChangeTag, StatusCell } from '../cells';
import { displayName, type LibraryRow } from '../data';
import { ocrState } from '../format';
import { SnippetLine } from '../Highlight';
import { groupByMonth, monthLabel } from '../months';
import { SourceBadge, hueKind } from '../SourceBadge';
import type { SearchSnippet } from '../../../types/generated';
import styles from './Search.module.css';

/** Most snippets shown under one result. */
const MAX_SNIPPETS = 2;

/** The server cuts a passage per search word, so one passage can come back once for each. */
function joinPassages(snippets: readonly SearchSnippet[]): SearchSnippet[] {
  const passages = new Map<string, SearchSnippet>();
  for (const s of snippets) {
    const key = `${s.start_offset} ${s.end_offset} ${s.text}`;
    const known = passages.get(key);
    const ranges = [...(known?.highlight_ranges ?? []), ...s.highlight_ranges];
    const isNew = (r: (typeof ranges)[number], i: number) => ranges.findIndex((o) => o.start === r.start && o.end === r.end) === i;
    passages.set(key, { ...s, highlight_ranges: ranges.filter(isNew).sort((a, b) => a.start - b.start) });
  }
  return [...passages.values()];
}

/**
 * The passages with the most matches, in document order. One that overlaps another already
 * chosen is skipped.
 */
export function topSnippets(snippets: readonly SearchSnippet[] | undefined, max = MAX_SNIPPETS): SearchSnippet[] {
  if (!snippets || snippets.length === 0) return [];
  const chosen: SearchSnippet[] = [];
  const ranked = joinPassages(snippets).sort((a, b) => b.highlight_ranges.length - a.highlight_ranges.length);
  for (const s of ranked) {
    if (chosen.length >= max) break;
    const overlaps = chosen.some(
      (c) => c.text === s.text || (s.start_offset < c.end_offset && c.start_offset < s.end_offset),
    );
    if (!overlaps) chosen.push(s);
  }
  return chosen.sort((a, b) => a.start_offset - b.start_offset);
}

interface ResultListProps {
  rows: LibraryRow[];
  /** Month headings between results (date order); a flat list in relevance order. */
  byMonth: boolean;
  selected: ReadonlySet<string>;
  onToggle: (id: string, selected: boolean) => void;
  /** Where a result opens: this page with the document drawer on it (it finds the search words). */
  href: (id: string) => string;
  /** History state for those links, so closing the drawer goes back to the results. */
  linkState: unknown;
  sourceName: (row: LibraryRow) => string;
  isLoading: boolean;
  emptyState: ReactNode;
}

/** Search results: the page or picture, its title, who and when, and the matching passages. */
export function ResultList({ rows, byMonth, selected, onToggle, href, linkState, sourceName, isLoading, emptyState }: ResultListProps) {
  const { t, i18n } = useTranslation();
  const rowIds = useMemo(() => rows.map((r) => r.id), [rows]);
  useAcknowledgeOnLeave('document', rowIds);
  const groups = useMemo(() => (byMonth ? groupByMonth(rows, (r) => r.created_at) : null), [rows, byMonth]);

  if (isLoading && rows.length === 0) {
    return (
      <div className={styles.loading} role="status" aria-label={t('library.search.loading', 'Searching…')}>
        {Array.from({ length: 4 }, (_, i) => (
          <div key={i} className={styles.skeletonRow} aria-hidden="true">
            <span className={styles.skeletonThumb} />
            <Skeleton lines={3} height={12} />
          </div>
        ))}
      </div>
    );
  }
  if (rows.length === 0) return <div className={styles.emptyPanel}>{emptyState}</div>;

  const item = (row: LibraryRow) => (
    <Result
      key={row.id}
      row={row}
      isSelected={selected.has(row.id)}
      onToggle={onToggle}
      href={href(row.id)}
      linkState={linkState}
      sourceName={sourceName(row)}
      lng={i18n.language}
    />
  );

  if (!groups) {
    return (
      <section className={styles.group} aria-label={t('library.search.results', 'Results')} aria-busy={isLoading || undefined}>
        <ol className={styles.results}>{rows.map(item)}</ol>
      </section>
    );
  }
  return (
    <div className={styles.groups} aria-busy={isLoading || undefined}>
      {groups.map((g) => (
        <MonthGroup key={g.key} title={g.key ? monthLabel(g.key, i18n.language) : t('library.undated', 'Undated')} count={g.items.length}>
          {g.items.map(item)}
        </MonthGroup>
      ))}
    </div>
  );
}

function MonthGroup({ title, count, children }: { title: string; count: number; children: ReactNode }) {
  const { t } = useTranslation();
  const id = useId();
  return (
    <section className={styles.group} aria-labelledby={id}>
      <h2 id={id} className={styles.monthHeading}>
        {title}
        <span className={styles.monthCount}>
          {t('library.search.monthCount', { count, defaultValue: '{{count}} results', defaultValue_one: '1 result' })}
        </span>
      </h2>
      <ol className={styles.results}>{children}</ol>
    </section>
  );
}

interface ResultProps {
  row: LibraryRow;
  isSelected: boolean;
  onToggle: (id: string, selected: boolean) => void;
  href: string;
  linkState: unknown;
  sourceName: string;
  lng: string;
}

function Result({ row, isSelected, onToggle, href, linkState, sourceName, lng }: ResultProps) {
  const { t } = useTranslation();
  const name = displayName(row);
  const snippets = topSnippets(row.snippets);
  const notIndexed = ocrState(row.ocr_status) !== 'completed';
  const cameIn = hueKind(row) !== 'upload';
  return (
    <li className={styles.result} data-selected={isSelected || undefined}>
      <span className={styles.select}>
        <Checkbox
          aria-label={t('library.selectDocument', { name, defaultValue: 'Select {{name}}' })}
          isSelected={isSelected}
          onChange={(next) => onToggle(row.id, next)}
        />
      </span>
      {/* The name link below is the one in the tab order; the preview is a larger target for the pointer. */}
      <Link
        to={href}
        state={linkState}
        className={styles.thumb}
        data-kind={row.glance?.is_photo ? 'photo' : 'paper'}
        tabIndex={-1}
        aria-hidden="true"
      >
        <DocumentThumbnail documentId={row.id} mimeType={row.mime_type} size="page" />
      </Link>
      <div className={styles.main}>
        <h3 className={styles.title}>
          <Link to={href} state={linkState} className={styles.name} title={name}>
            {documentTitle(name)}
          </Link>
          <ChangeTag id={row.id} />
        </h3>
        <div className={styles.meta}>
          <span>{tileMeta(row, lng)}</span>
          {cameIn ? <SourceBadge row={row} name={sourceName} variant="chip" /> : null}
          {notIndexed ? <StatusCell row={row} /> : null}
          {row.labels.map((l) => (
            <Label key={l.id} label={l} size="small" />
          ))}
        </div>
        {snippets.length > 0 ? (
          <ul className={styles.snippets}>
            {snippets.map((s, i) => (
              <li key={i} className={styles.snippetItem}>
                <SnippetLine snippet={s} />
              </li>
            ))}
          </ul>
        ) : (
          <p className={styles.nameOnly}>{t('library.search.nameMatch', 'Matched on the file name')}</p>
        )}
      </div>
    </li>
  );
}
