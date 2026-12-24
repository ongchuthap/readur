import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, FilterChip, Select, SelectItem, type FilterChipProps } from '../../ui';
import type { SavedFilter } from '../../services/api';
import { useGroups } from '../groups';
import type { LabelData } from '../labels';
import { SaveFilterButton } from '../savedFilters';
import type { LibrarySource, PaperFacets } from './data';
import {
  ANY_DAY,
  DAY_PRESETS,
  DaysPanel,
  type DayWindow,
  LabelPanel,
  SourcePanel,
  STATUS_WORDS,
  StatusPanel,
  TypePanel,
} from './filterPanels';
import { TYPE_GROUP_LABELS } from './mime';
import { TextPanel, ValuePanel } from './paperPanels';
import { SORT_FIELDS, UPLOADED, WATCHED, hasFilters, type LibraryQuery, type QueryPatch, type SortField } from './urlState';
import styles from './Library.module.css';

export const SORT_LABELS: Record<SortField, { key: string; fallback: string }> = {
  created_at: { key: 'library.columns.added', fallback: 'Added' },
  updated_at: { key: 'library.columns.updated', fallback: 'Updated' },
  filename: { key: 'library.columns.name', fallback: 'Name' },
  file_size: { key: 'library.columns.size', fallback: 'Size' },
  ocr_status: { key: 'library.columns.status', fallback: 'Status' },
  mime_type: { key: 'library.columns.type', fallback: 'Type' },
  document_date: { key: 'library.filters.dated', fallback: 'Document date' },
};

interface FilterStripProps {
  query: LibraryQuery;
  update: (patch: QueryPatch) => void;
  clearFilters: () => void;
  labels: LabelData[];
  sources: LibrarySource[];
  paper: PaperFacets;
  savedFilters: SavedFilter[] | null;
  /** The search field (and its help), at the start of the strip. */
  search?: ReactNode;
  /** View controls at the end of the strip (order, layout, density). */
  controls?: ReactNode;
}

/** "First, +2" for a chip value. */
function summarize(names: string[]): string | undefined {
  if (names.length === 0) return undefined;
  return names.length === 1 ? names[0] : `${names[0]} +${names.length - 1}`;
}

/** Documents by what the paper says of itself: its kind, who issued it and its date. */
function PaperChips({ query, update, paper }: { query: LibraryQuery; update: (patch: QueryPatch) => void; paper: PaperFacets }) {
  const { t } = useTranslation();
  const daysText = useDaysText();
  const dated = { from: query.datedFrom, to: query.datedTo, within: query.datedWithin };
  const setDated = ({ from, to, within }: DayWindow) =>
    update({ datedFrom: from, datedTo: to, datedWithin: within });
  return (
    <>
      <FilterChip
        label={t('library.filters.kind', 'Document type')}
        value={summarize(query.kinds)}
        isActive={query.kinds.length > 0}
        onClear={() => update({ kinds: [] })}
        popover={
          <ValuePanel
            values={paper.kinds}
            value={query.kinds}
            onChange={(kinds) => update({ kinds })}
            empty={t('library.filters.noKinds', 'No document has a type yet')}
          />
        }
      />
      <FilterChip
        label={t('library.filters.issuer', 'Issued by')}
        value={summarize(query.issuers)}
        isActive={query.issuers.length > 0}
        onClear={() => update({ issuers: [] })}
        popover={
          <ValuePanel
            values={paper.issuers}
            value={query.issuers}
            onChange={(issuers) => update({ issuers })}
            empty={t('library.filters.noIssuers', 'No document names its issuer yet')}
          />
        }
      />
      <FilterChip
        label={t('library.filters.dated', 'Document date')}
        value={daysText(dated)}
        isActive={daysText(dated) !== undefined}
        onClear={() => setDated(ANY_DAY)}
        popover={<DaysPanel value={dated} onChange={setDated} />}
      />
    </>
  );
}

/** What a chip says of the days picked, or nothing when any day will do. */
function useDaysText() {
  const { t } = useTranslation();
  return ({ from, to, within }: DayWindow): string | undefined => {
    const preset = DAY_PRESETS.find((p) => p.days === within);
    if (preset) return t(preset.key, preset.fallback);
    if (within) return t('library.added.days', { count: within, defaultValue: 'Last {{count}} days' });
    return from || to ? `${from ?? '…'} – ${to ?? '…'}` : undefined;
  };
}

/**
 * Search, the filter chips and view controls. The chips used less stay behind "More filters"
 * until they are asked for or in use.
 */
export function FilterStrip({ query, update, clearFilters, labels, sources, paper, savedFilters, search, controls }: FilterStripProps) {
  const { t } = useTranslation();
  const groups = useGroups();
  const [more, setMore] = useState(false);

  const typeNames = query.types.map((g) => t(TYPE_GROUP_LABELS[g].key, TYPE_GROUP_LABELS[g].fallback));
  const labelNames = query.labels.map((id) => labels.find((l) => l.id === id)?.name ?? '…');
  return (
    <div className={styles.strip} role="search" aria-label={t('library.filters.region', 'Search and filter')}>
      {search ? <div className={styles.searchGroup}>{search}</div> : null}
      <div className={styles.chips}>
        {query.group ? (
          <FilterChip
            label={t('groups.group', 'Group')}
            value={groups?.find((g) => g.id === query.group)?.name ?? '…'}
            isActive
            onPress={() => update({ group: null })}
            onClear={() => update({ group: null })}
          />
        ) : null}
        <PaperChips query={query} update={update} paper={paper} />
        <FilterChip
          label={t('library.filters.collection', 'Label')}
          value={summarize(labelNames)}
          isActive={query.labels.length > 0}
          onClear={() => update({ labels: [] })}
          popover={<LabelPanel labels={labels} value={query.labels} onChange={(ids) => update({ labels: ids })} />}
        />
        <FilterChip
          label={t('library.filters.fileType', 'File type')}
          value={summarize(typeNames)}
          isActive={query.types.length > 0}
          onClear={() => update({ types: [] })}
          popover={<TypePanel value={query.types} onChange={(types) => update({ types })} />}
        />
        <MoreChips query={query} update={update} sources={sources} paper={paper} all={more} />
        <Button size="sm" variant="ghost" aria-expanded={more} onPress={() => setMore(!more)}>
          {more ? t('library.filters.fewer', 'Fewer filters') : t('library.filters.more', 'More filters')}
        </Button>
        {hasFilters(query) ? (
          <button type="button" className={styles.clearAll} onClick={clearFilters}>
            {t('library.filters.clearAll', 'Clear all')}
          </button>
        ) : null}
        <SaveFilterButton query={query} filters={savedFilters} />
      </div>
      {controls ? <div className={styles.viewControls}>{controls}</div> : null}
    </div>
  );
}

/** The chips used less: all of them, or only those in use. */
function MoreChips({
  query,
  update,
  sources,
  paper,
  all,
}: Pick<FilterStripProps, 'query' | 'update' | 'sources' | 'paper'> & { all: boolean }) {
  const { t } = useTranslation();
  const sourceNames = query.sources.map((id) =>
    id === UPLOADED
      ? t('library.source.upload', 'Upload')
      : id === WATCHED
        ? t('library.source.watch', 'Watch folder')
        : (sources.find((s) => s.id === id)?.name ?? '…'),
  );
  const daysText = useDaysText();
  const added = { from: query.from, to: query.to, within: query.addedWithin };
  const setAdded = ({ from, to, within }: DayWindow) => update({ from, to, addedWithin: within });
  const number = t('knowledge.number', 'Number');
  const name = t('library.filters.name', 'File name');
  const chips: FilterChipProps[] = [
    {
      label: t('knowledge.signer', 'Signed by'),
      value: summarize(query.signers),
      isActive: query.signers.length > 0,
      onClear: () => update({ signers: [] }),
      popover: (
        <ValuePanel
          values={paper.signers}
          value={query.signers}
          onChange={(signers) => update({ signers })}
          empty={t('library.filters.noSigners', 'No document names who signed it yet')}
        />
      ),
    },
    {
      label: number,
      value: query.number ?? undefined,
      isActive: query.number !== null,
      onClear: () => update({ number: null }),
      popover: (
        <TextPanel
          label={number}
          value={query.number}
          onChange={(v) => update({ number: v })}
          hint={t('library.filters.numberHint', 'Any part of it, with or without marks and accents')}
        />
      ),
    },
    {
      label: name,
      value: query.name ?? undefined,
      isActive: query.name !== null,
      onClear: () => update({ name: null }),
      popover: (
        <TextPanel
          label={name}
          value={query.name}
          onChange={(v) => update({ name: v })}
          hint={t('library.filters.nameHint', 'Words of the name, in any order')}
        />
      ),
    },
    {
      label: t('library.filters.source', 'Source'),
      value: summarize(sourceNames),
      isActive: query.sources.length > 0,
      onClear: () => update({ sources: [] }),
      popover: <SourcePanel sources={sources} value={query.sources} onChange={(ids) => update({ sources: ids })} />,
    },
    {
      label: t('library.filters.added', 'Added'),
      value: daysText(added),
      isActive: daysText(added) !== undefined,
      onClear: () => setAdded(ANY_DAY),
      popover: <DaysPanel value={added} onChange={setAdded} />,
    },
    {
      label: t('library.filters.status', 'Status'),
      value: query.status ? t(STATUS_WORDS[query.status].key, STATUS_WORDS[query.status].fallback) : undefined,
      isActive: query.status !== null,
      onClear: () => update({ status: null }),
      popover: <StatusPanel value={query.status} onChange={(status) => update({ status })} />,
    },
  ];
  return chips.filter((c) => all || c.isActive).map((c) => <FilterChip key={c.label} {...c} />);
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
