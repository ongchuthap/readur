import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Around } from '../../types/generated';
import { Button, FilterChip, Segmented, TextField } from '../../ui';
import { Share, ViewList } from '../../ui/icons';
import { GROUPS, type UseAddress } from './address';
import { useGroupNames } from './AroundView';
import styles from './Relations.module.css';

const YEARS = { from: 1800, to: 2200 };

export interface FiltersProps extends Pick<UseAddress, 'address' | 'change'> {
  around: Around;
  as: 'diagram' | 'list';
}

/** Which kinds of links, from when, and as a picture or a list. */
export function Filters({ address: { only, year, suggested }, change, around, as }: FiltersProps) {
  const { t } = useTranslation();
  const names = useGroupNames();
  // Kinds filtered away are counted as none, and stay to be chosen.
  const offered = GROUPS.filter((g) => around.total[g] > 0 || only.length > 0);
  return (
    <div className={styles.bar}>
      <div className={styles.chips}>
        {offered.length > 1
          ? offered.map((group) => (
              <FilterChip
                key={group}
                label={names[group]}
                value={around.total[group] || undefined}
                isActive={only.includes(group)}
                onPress={() => change({ only: only.includes(group) ? only.filter((g) => g !== group) : [...only, group] })}
              />
            ))
          : null}
        <FilterChip label={t('relations.confirmedOnly', 'Only confirmed')} isActive={!suggested} onPress={() => change({ suggested: !suggested })} />
        <FilterChip
          label={t('relations.time', 'Year')}
          value={year ?? undefined}
          isActive={year !== null}
          onClear={() => change({ year: null })}
          popover={<YearForm year={year} onPick={(next) => change({ year: next })} />}
        />
      </div>
      <Segmented
        label={t('relations.showAs', 'Show as')}
        value={as}
        onChange={(next) => change({ as: next })}
        items={[
          { id: 'diagram', label: t('relations.diagram', 'Diagram'), icon: <Share fontSize="inherit" /> },
          { id: 'list', label: t('relations.list', 'List'), icon: <ViewList fontSize="inherit" /> },
        ]}
      />
    </div>
  );
}

function YearForm({ year, onPick }: { year: number | null; onPick: (year: number) => void }) {
  const { t } = useTranslation();
  const now = new Date().getFullYear();
  const [text, setText] = useState(String(year ?? ''));
  const typed = Number(text);
  const isYear = Number.isInteger(typed) && typed >= YEARS.from && typed <= YEARS.to;
  return (
    <form
      className={styles.yearForm}
      onSubmit={(event) => {
        event.preventDefault();
        if (isYear) onPick(typed);
      }}
    >
      <TextField
        label={t('relations.time', 'Year')}
        description={t('relations.timeHint', 'Only what held in that year')}
        value={text}
        onChange={setText}
        inputMode="numeric"
        maxLength={4}
      />
      <span className={styles.actions}>
        <Button type="submit" size="sm" isDisabled={!isYear}>
          {t('relations.showYear', 'Show')}
        </Button>
        <Button size="sm" variant="ghost" onPress={() => onPick(now)}>
          {t('relations.now', 'This year')}
        </Button>
      </span>
    </form>
  );
}
