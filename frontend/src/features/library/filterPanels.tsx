import { useContext, useMemo, useState } from 'react';
import { OverlayTriggerStateContext, Radio, RadioGroup } from 'react-aria-components';
import { useTranslation } from 'react-i18next';
import { Button, Checkbox, SearchField, TextField } from '../../ui';
import type { LabelData } from '../labels';
import type { LibrarySource } from './data';
import { TYPE_GROUPS, TYPE_GROUP_LABELS, type TypeGroup } from './mime';
import { STATUSES, UPLOADED, WATCHED, type OcrStatus } from './urlState';
import styles from './Library.module.css';

export const toggle = <T,>(list: readonly T[], item: T): T[] =>
  list.includes(item) ? list.filter((x) => x !== item) : [...list, item];

export const STATUS_WORDS: Record<OcrStatus, { key: string; fallback: string }> = {
  pending: { key: 'library.status.pending', fallback: 'Pending' },
  processing: { key: 'library.status.processing', fallback: 'Processing' },
  completed: { key: 'library.status.completed', fallback: 'Indexed' },
  failed: { key: 'library.status.failed', fallback: 'Failed' },
};

export function TypePanel({ value, onChange }: { value: TypeGroup[]; onChange: (v: TypeGroup[]) => void }) {
  const { t } = useTranslation();
  return (
    <div className={styles.panelList}>
      {TYPE_GROUPS.map((g) => (
        <Checkbox
          key={g}
          label={t(TYPE_GROUP_LABELS[g].key, TYPE_GROUP_LABELS[g].fallback)}
          isSelected={value.includes(g)}
          onChange={() => onChange(toggle(value, g))}
        />
      ))}
    </div>
  );
}

/** Tick any labels, or other things with a name when `find` and `empty` word it for them. */
export function LabelPanel({
  labels,
  value,
  onChange,
  find,
  empty,
}: {
  labels: readonly Pick<LabelData, 'id' | 'name'>[];
  value: string[];
  onChange: (v: string[]) => void;
  find?: string;
  empty?: string;
}) {
  const { t } = useTranslation();
  const [filter, setFilter] = useState('');
  const shown = useMemo(() => {
    const q = filter.trim().toLocaleLowerCase();
    return q ? labels.filter((l) => l.name.toLocaleLowerCase().includes(q)) : labels;
  }, [labels, filter]);
  if (labels.length === 0) {
    return <p className={styles.panelEmpty}>{empty ?? t('library.filters.noLabels', 'No labels yet')}</p>;
  }
  const findLabel = find ?? t('library.filters.findLabel', 'Find a label');
  return (
    <div className={styles.panel}>
      <SearchField
        aria-label={findLabel}
        placeholder={findLabel}
        value={filter}
        onChange={setFilter}
        autoFocus
      />
      <div className={styles.panelList}>
        {shown.map((l) => (
          <Checkbox key={l.id} label={l.name} isSelected={value.includes(l.id)} onChange={() => onChange(toggle(value, l.id))} />
        ))}
        {shown.length === 0 ? (
          <p className={styles.panelEmpty}>{t('library.filters.noMatch', 'Nothing matches')}</p>
        ) : null}
      </div>
    </div>
  );
}

/** Closes the surrounding filter popover after a single-choice pick. */
export function useClosePopover() {
  const state = useContext(OverlayTriggerStateContext);
  return () => state?.close();
}

export function StatusPanel({ value, onChange }: { value: OcrStatus | null; onChange: (v: OcrStatus | null) => void }) {
  const { t } = useTranslation();
  const close = useClosePopover();
  return (
    <RadioGroup
      className={styles.panelList}
      aria-label={t('library.filters.status', 'Status')}
      value={value ?? 'any'}
      onChange={(v) => {
        onChange(v === 'any' ? null : (v as OcrStatus));
        close();
      }}
    >
      <Radio value="any" className={styles.radio}>
        {t('library.filters.any', 'Any')}
      </Radio>
      {STATUSES.map((s) => (
        <Radio key={s} value={s} className={styles.radio}>
          {t(STATUS_WORDS[s].key, STATUS_WORDS[s].fallback)}
        </Radio>
      ))}
    </RadioGroup>
  );
}

const KINDS = [UPLOADED, WATCHED];

/**
 * Uploads, the watch folder and each connection. The API cannot combine the first two with
 * specific connections, so picking one of those clears the connections and the other way round.
 */
export function SourcePanel({
  sources,
  value,
  onChange,
}: {
  sources: LibrarySource[];
  value: string[];
  onChange: (v: string[]) => void;
}) {
  const { t } = useTranslation();
  const kinds = value.filter((v) => KINDS.includes(v));
  const connections = value.filter((v) => !KINDS.includes(v));
  const kind = (id: string, label: string) => (
    <Checkbox label={label} isSelected={kinds.includes(id)} onChange={() => onChange(toggle(kinds, id))} />
  );
  return (
    <div className={styles.panelList}>
      {kind(UPLOADED, t('library.source.upload', 'Upload'))}
      {kind(WATCHED, t('library.source.watch', 'Watch folder'))}
      {sources.map((s) => (
        <Checkbox
          key={s.id}
          label={s.name}
          isSelected={connections.includes(s.id)}
          onChange={() => onChange(toggle(connections, s.id))}
        />
      ))}
    </div>
  );
}

export const DAY_PRESETS = [
  { id: '7d', days: 7, key: 'library.added.7d', fallback: 'Last 7 days' },
  { id: '30d', days: 30, key: 'library.added.30d', fallback: 'Last 30 days' },
  { id: '1y', days: 365, key: 'library.added.1y', fallback: 'Last year' },
] as const;

/** Days from one to another, or the last so many: one or the other, never both. */
export interface DayWindow {
  from: string | null;
  to: string | null;
  within: number | null;
}

export const ANY_DAY: DayWindow = { from: null, to: null, within: null };

export function DaysPanel({ value, onChange }: { value: DayWindow; onChange: (window: DayWindow) => void }) {
  const { t } = useTranslation();
  const close = useClosePopover();
  return (
    <div className={styles.panel}>
      <div className={styles.presets}>
        {DAY_PRESETS.map((p) => (
          <Button
            key={p.id}
            size="sm"
            variant="secondary"
            aria-pressed={value.within === p.days}
            onPress={() => {
              onChange({ ...ANY_DAY, within: p.days });
              close();
            }}
          >
            {t(p.key, p.fallback)}
          </Button>
        ))}
      </div>
      <DayRangeFields from={value.from} to={value.to} onChange={(range) => onChange({ ...range, within: null })} />
    </div>
  );
}

export const DUE_PRESETS = [
  { days: 7, key: 'library.due.7d', fallback: 'Next 7 days' },
  { days: 30, key: 'library.due.30d', fallback: 'Next 30 days' },
  { days: 90, key: 'library.due.90d', fallback: 'Next 90 days' },
] as const;

/** Deadlines ahead: within one of the usual stretches. */
export function DuePanel({ value, onChange }: { value: number | null; onChange: (days: number) => void }) {
  const { t } = useTranslation();
  const close = useClosePopover();
  return (
    <div className={styles.presets}>
      {DUE_PRESETS.map(({ days, key, fallback }) => (
        <Button
          key={days}
          size="sm"
          variant="secondary"
          aria-pressed={value === days}
          onPress={() => {
            onChange(days);
            close();
          }}
        >
          {t(key, fallback)}
        </Button>
      ))}
    </div>
  );
}

interface DayRange {
  from: string | null;
  to: string | null;
}

/** The first and the last day of a range, either of which may be left open. */
function DayRangeFields({ from, to, onChange }: DayRange & { onChange: (range: DayRange) => void }) {
  const { t } = useTranslation();
  return (
    <div className={styles.dateRow}>
      <TextField
        type="date"
        label={t('library.added.from', 'From')}
        value={from ?? ''}
        onChange={(v) => onChange({ from: v || null, to })}
      />
      <TextField
        type="date"
        label={t('library.added.to', 'To')}
        value={to ?? ''}
        onChange={(v) => onChange({ from, to: v || null })}
        isInvalid={Boolean(from && to && from > to)}
        errorMessage={t('library.added.order', 'The end date is before the start date')}
      />
    </div>
  );
}
