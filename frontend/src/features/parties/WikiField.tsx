import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import { Button, TextField, type TextFieldProps } from '../../ui';
import styles from './Parties.module.css';

const DELAY_MS = 200;
const MOST = 5;
/** A name begun with `[[` at the end of the text. */
const BEGUN = /\[\[([^[\]\n]+)$/;

export type WikiFieldProps = Omit<TextFieldProps, 'multiline' | 'description' | 'value' | 'onChange'> & {
  value: string;
  onChange: (value: string) => void;
};

/** A text box in which `[[Name]]` becomes a link; offers the names of records while one is typed. */
export function WikiField({ value, onChange, ...rest }: WikiFieldProps) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const begun = BEGUN.exec(value)?.[1].trim() ?? '';
  const [names, setNames] = useState<string[]>([]);

  useEffect(() => {
    if (!begun) {
      setNames([]);
      return undefined;
    }
    let live = true;
    const timer = setTimeout(() => {
      partyService
        .list({ query: begun, limit: MOST })
        .then((res) => live && setNames([...new Set(res.data.parties.map((p) => p.name))]))
        .catch(() => live && setNames([]));
    }, DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [begun]);

  const complete = (name: string) => {
    onChange(`${value.replace(BEGUN, '')}[[${name}]] `);
    box.current?.querySelector('textarea')?.focus();
  };

  return (
    <div ref={box} className={styles.wiki}>
      <TextField
        {...rest}
        multiline
        value={value}
        onChange={onChange}
        description={t('parties.wikiHint', '[[Name]] links to the record or document of that name.')}
      />
      {begun && names.length > 0 ? (
        <div role="group" aria-label={t('parties.wikiNames', 'Names to link')} className={styles.actions}>
          {names.map((name) => (
            <Button key={name} size="sm" onPress={() => complete(name)}>
              {name}
            </Button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
