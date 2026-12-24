import { useMemo, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { fold } from '../../lib/fold';
import { Button, Checkbox, SearchField, TextField } from '../../ui';
import type { FacetItem } from '../../types/generated';
import { toggle, useClosePopover } from './filterPanels';
import styles from './Library.module.css';

/** A list longer than this gets a field to find a value in it. */
const FIND_FROM = 8;

/** Tick any of the values found on documents, the commonest first. */
export function ValuePanel({
  values,
  value,
  onChange,
  empty,
}: {
  values: FacetItem[];
  value: string[];
  onChange: (v: string[]) => void;
  /** What to say when no document has any. */
  empty: string;
}) {
  const { t } = useTranslation();
  const [filter, setFilter] = useState('');
  // A value from a link may be one no document has any more; it must stay possible to untick it.
  const all = useMemo(() => {
    const known = new Set(values.map((v) => v.value));
    return [...value.filter((v) => !known.has(v)).map((v) => ({ value: v, count: 0 })), ...values];
  }, [values, value]);
  const shown = useMemo(() => {
    const wanted = fold(filter);
    return wanted ? all.filter((v) => fold(v.value).includes(wanted)) : all;
  }, [all, filter]);
  if (all.length === 0) return <p className={styles.panelEmpty}>{empty}</p>;
  return (
    <div className={styles.panel}>
      {all.length > FIND_FROM ? (
        <SearchField
          aria-label={t('library.filters.find', 'Find')}
          placeholder={t('library.filters.find', 'Find')}
          value={filter}
          onChange={setFilter}
          autoFocus
        />
      ) : null}
      <div className={styles.panelList}>
        {shown.map((v) => (
          <Checkbox
            key={v.value}
            label={
              <span className={styles.facet}>
                <span>{v.value}</span>
                <span className={styles.facetCount}>{v.count}</span>
              </span>
            }
            aria-label={v.value}
            isSelected={value.includes(v.value)}
            onChange={() => onChange(toggle(value, v.value))}
          />
        ))}
        {shown.length === 0 ? <p className={styles.panelEmpty}>{t('library.filters.noMatch', 'Nothing matches')}</p> : null}
      </div>
    </div>
  );
}

/** One line of text, applied with Enter or the button: a search for every letter typed would jump. */
export function TextPanel({
  label,
  value,
  onChange,
  hint,
}: {
  label: string;
  value: string | null;
  onChange: (v: string | null) => void;
  hint: string;
}) {
  const { t } = useTranslation();
  const close = useClosePopover();
  const [text, setText] = useState(value ?? '');
  const apply = (event: FormEvent) => {
    event.preventDefault();
    onChange(hasWord(text) ? text.trim() : null);
    close();
  };
  return (
    <form className={styles.panel} onSubmit={apply}>
      <TextField label={label} value={text} onChange={setText} description={hint} autoFocus />
      <Button type="submit" size="sm" variant="primary" isDisabled={text.trim() !== '' && !hasWord(text)}>
        {t('library.filters.apply', 'Apply')}
      </Button>
    </form>
  );
}

/** The server refuses a number or name without a letter or a digit. */
const hasWord = (text: string) => /[\p{L}\p{N}]/u.test(text);
