import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, FilterChip, Select, SelectItem } from '../../ui';
import type { SavedFilter } from '../../services/api';
import { SaveFilterButton } from '../savedFilters';
import { NO_FILTERS, SORT_FIELDS, hasFilters, type LibraryQuery, type QueryPatch, type SortField } from './urlState';
import { useFilterChips, type FilterFacets } from './useFilterChips';
import styles from './Library.module.css';

export const SORT_LABELS: Record<SortField, { key: string; fallback: string }> = {
  created_at: { key: 'library.columns.added', fallback: 'Added' },
  updated_at: { key: 'library.columns.updated', fallback: 'Updated' },
  filename: { key: 'library.columns.name', fallback: 'Name' },
  file_size: { key: 'library.columns.size', fallback: 'Size' },
  ocr_status: { key: 'library.columns.status', fallback: 'Status' },
  mime_type: { key: 'library.columns.type', fallback: 'Type' },
  document_date: { key: 'library.filters.dated', fallback: 'Document date' },
  due_date: { key: 'knowledge.due', fallback: 'Due' },
};

interface FilterChipsProps extends FilterFacets {
  query: LibraryQuery;
  update: (patch: QueryPatch) => void;
  /** Goes on to further lines on a phone too, rather than scrolling sideways. */
  wrap?: boolean;
  /** After the chips, e.g. what to do with them. */
  children?: ReactNode;
}

/** The filter chips. Those used less stay behind "More filters" until asked for or in use. */
export function FilterChips({ query, update, wrap, children, ...facets }: FilterChipsProps) {
  const { t } = useTranslation();
  const chips = useFilterChips(query, update, facets);
  const [more, setMore] = useState(false);
  return (
    <div className={styles.chips} data-wrap={wrap || undefined}>
      {chips
        .filter((c) => more || c.common || c.isActive)
        .map(({ common: _, ...chip }) => (
          <FilterChip key={chip.label} {...chip} />
        ))}
      <Button size="sm" variant="ghost" aria-expanded={more} onPress={() => setMore(!more)}>
        {more ? t('library.filters.fewer', 'Fewer filters') : t('library.filters.more', 'More filters')}
      </Button>
      {hasFilters(query) ? (
        <button type="button" className={styles.clearAll} onClick={() => update(NO_FILTERS)}>
          {t('library.filters.clearAll', 'Clear all')}
        </button>
      ) : null}
      {children}
    </div>
  );
}

interface FilterStripProps extends FilterFacets {
  query: LibraryQuery;
  update: (patch: QueryPatch) => void;
  savedFilters: SavedFilter[] | null;
  /** The search field (and its help), at the start of the strip. */
  search?: ReactNode;
  /** View controls at the end of the strip (order, layout, density). */
  controls?: ReactNode;
}

/** Search, the filter chips and view controls. */
export function FilterStrip({ savedFilters, search, controls, ...filters }: FilterStripProps) {
  const { t } = useTranslation();
  return (
    <div className={styles.strip} role="search" aria-label={t('library.filters.region', 'Search and filter')}>
      {search ? <div className={styles.searchGroup}>{search}</div> : null}
      <FilterChips {...filters}>
        <SaveFilterButton query={filters.query} filters={savedFilters} />
      </FilterChips>
      {controls ? <div className={styles.viewControls}>{controls}</div> : null}
    </div>
  );
}

/** Field and direction in one menu, for screens where the table's column heads are not shown. */
export function SortSelect({ query, update, className }: { query: LibraryQuery; update: (patch: QueryPatch) => void; className?: string }) {
  const { t } = useTranslation();
  const items = SORT_FIELDS.flatMap((f) =>
    (['desc', 'asc'] as const).map((o) => ({
      id: `${f}:${o}`,
      name: t(o === 'desc' ? 'library.sort.desc' : 'library.sort.asc', {
        field: t(SORT_LABELS[f].key, SORT_LABELS[f].fallback),
        defaultValue: o === 'desc' ? '{{field}}, descending' : '{{field}}, ascending',
      }),
    })),
  );
  return (
    <Select
      className={className}
      aria-label={t('library.sort.label', 'Sort by')}
      items={items}
      selectedKey={`${query.sort}:${query.order}`}
      onSelectionChange={(key) => {
        const [sort, order] = String(key).split(':') as [SortField, 'asc' | 'desc'];
        update({ sort, order });
      }}
    >
      {(item) => <SelectItem id={item.id}>{item.name}</SelectItem>}
    </Select>
  );
}
