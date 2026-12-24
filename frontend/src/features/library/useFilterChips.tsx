import type { FilterChipProps } from '../../ui';
import { useTranslation } from 'react-i18next';
import { useGroups } from '../groups';
import type { LabelData } from '../labels';
import type { LibrarySource, PaperFacets } from './data';
import {
  ANY_DAY,
  DAY_PRESETS,
  DUE_PRESETS,
  DaysPanel,
  type DayWindow,
  DuePanel,
  LabelPanel,
  SourcePanel,
  STATUS_WORDS,
  StatusPanel,
  TypePanel,
} from './filterPanels';
import { TYPE_GROUP_LABELS } from './mime';
import { TextPanel, ValuePanel } from './paperPanels';
import { UPLOADED, WATCHED, type LibraryQuery, type QueryPatch } from './urlState';

/** What there is to filter by. */
export interface FilterFacets {
  labels: LabelData[];
  sources: LibrarySource[];
  paper: PaperFacets;
}

export type LibraryChip = FilterChipProps & {
  /** Always in the strip, not only when in use. */
  common?: boolean;
};

type Update = (patch: QueryPatch) => void;

/** "First, +2" for a chip value. */
export function summarize(names: string[]): string | undefined {
  if (names.length === 0) return undefined;
  return names.length === 1 ? names[0] : `${names[0]} +${names.length - 1}`;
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

/** Documents by what the paper says of itself: its kind, who issued and signed it, its number and days. */
function usePaperChips(query: LibraryQuery, update: Update, paper: PaperFacets) {
  const { t } = useTranslation();
  const daysText = useDaysText();
  const dated = { from: query.datedFrom, to: query.datedTo, within: query.datedWithin };
  const setDated = ({ from, to, within }: DayWindow) =>
    update({ datedFrom: from, datedTo: to, datedWithin: within });
  const number = t('knowledge.number', 'Number');
  const due = DUE_PRESETS.find((p) => p.days === query.dueWithin);
  const kind: LibraryChip = {
    common: true,
    label: t('library.filters.kind', 'Document type'),
    value: summarize(query.kinds),
    isActive: query.kinds.length > 0,
    onClear: () => update({ kinds: [] }),
    popover: (
      <ValuePanel
        values={paper.kinds}
        value={query.kinds}
        onChange={(kinds) => update({ kinds })}
        empty={t('library.filters.noKinds', 'No document has a type yet')}
      />
    ),
  };
  const issuer: LibraryChip = {
    common: true,
    label: t('library.filters.issuer', 'Issued by'),
    value: summarize(query.issuers),
    isActive: query.issuers.length > 0,
    onClear: () => update({ issuers: [] }),
    popover: (
      <ValuePanel
        values={paper.issuers}
        value={query.issuers}
        onChange={(issuers) => update({ issuers })}
        empty={t('library.filters.noIssuers', 'No document names its issuer yet')}
      />
    ),
  };
  const day: LibraryChip = {
    common: true,
    label: t('library.filters.dated', 'Document date'),
    value: daysText(dated),
    isActive: daysText(dated) !== undefined,
    onClear: () => setDated(ANY_DAY),
    popover: <DaysPanel value={dated} onChange={setDated} />,
  };
  const deadline: LibraryChip = {
    label: t('knowledge.due', 'Due'),
    value: due
      ? t(due.key, due.fallback)
      : query.dueWithin
        ? t('library.due.days', { count: query.dueWithin, defaultValue: 'Next {{count}} days' })
        : undefined,
    isActive: query.dueWithin !== null,
    onClear: () => update({ dueWithin: null }),
    popover: <DuePanel value={query.dueWithin} onChange={(days) => update({ dueWithin: days })} />,
  };
  const signer: LibraryChip = {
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
  };
  const numbered: LibraryChip = {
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
  };
  return { common: [kind, issuer, day], less: [deadline, signer, numbered] };
}

/** Documents by their file: its name, where it came from, when, and how far it is read. */
function useFileChips(query: LibraryQuery, update: Update, sources: LibrarySource[]): LibraryChip[] {
  const { t } = useTranslation();
  const daysText = useDaysText();
  const sourceNames = query.sources.map((id) =>
    id === UPLOADED
      ? t('library.source.upload', 'Upload')
      : id === WATCHED
        ? t('library.source.watch', 'Watch folder')
        : (sources.find((s) => s.id === id)?.name ?? '…'),
  );
  const added = { from: query.from, to: query.to, within: query.addedWithin };
  const setAdded = ({ from, to, within }: DayWindow) => update({ from, to, addedWithin: within });
  const name = t('library.filters.name', 'File name');
  return [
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
}

/** Every filter of the library as a chip, the common ones first. */
export function useFilterChips(query: LibraryQuery, update: Update, facets: FilterFacets): LibraryChip[] {
  const { t } = useTranslation();
  const groups = useGroups();
  const paper = usePaperChips(query, update, facets.paper);
  const file = useFileChips(query, update, facets.sources);
  const typeNames = query.types.map((g) => t(TYPE_GROUP_LABELS[g].key, TYPE_GROUP_LABELS[g].fallback));
  const labelNames = query.labels.map((id) => facets.labels.find((l) => l.id === id)?.name ?? '…');
  // Picked in the sidebar; here it can only be left.
  const group: LibraryChip = {
    label: t('groups.group', 'Group'),
    value: groups?.find((g) => g.id === query.group)?.name ?? '…',
    isActive: true,
    onPress: () => update({ group: null }),
    onClear: () => update({ group: null }),
  };
  return [
    ...(query.group ? [group] : []),
    ...paper.common,
    {
      common: true,
      label: t('library.filters.collection', 'Label'),
      value: summarize(labelNames),
      isActive: query.labels.length > 0,
      onClear: () => update({ labels: [] }),
      popover: <LabelPanel labels={facets.labels} value={query.labels} onChange={(ids) => update({ labels: ids })} />,
    },
    {
      common: true,
      label: t('library.filters.fileType', 'File type'),
      value: summarize(typeNames),
      isActive: query.types.length > 0,
      onClear: () => update({ types: [] }),
      popover: <TypePanel value={query.types} onChange={(types) => update({ types })} />,
    },
    ...paper.less,
    ...file,
  ];
}
