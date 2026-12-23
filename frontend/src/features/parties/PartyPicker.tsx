import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { PartyKind, PartyRef } from '../../types/generated';
import { Button, SearchField, TruncatedText } from '../../ui';
import { Add, Business, Person } from '../../ui/icons';
import { useAct } from './useAct';
import styles from './Parties.module.css';

const SEARCH_DELAY_MS = 250;
const MAX_RESULTS = 8;

export interface PartyPickerProps {
  label: string;
  /** Only records of this kind. */
  kind?: PartyKind;
  /** Records not offered. */
  exclude?: readonly string[];
  /** Offers to make a record of the name typed when none fits. */
  canCreate?: boolean;
  onPick: (party: PartyRef) => void;
}

/** Finds a record by name, phone or number, or makes one. */
export function PartyPicker({ label, kind, exclude = [], canCreate = false, onPick }: PartyPickerProps) {
  const { t } = useTranslation();
  const { act, busy } = useAct();
  const [query, setQuery] = useState('');
  const [matches, setMatches] = useState<PartyRef[] | null>(null);
  const name = query.trim();

  useEffect(() => {
    if (!name) {
      setMatches(null);
      return undefined;
    }
    let live = true;
    const timer = setTimeout(() => {
      partyService
        .list({ kind, query: name, limit: MAX_RESULTS + exclude.length })
        .then((res) => live && setMatches(res.data.parties))
        .catch(() => live && setMatches([]));
    }, SEARCH_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [name, kind, exclude.length]);

  const create = (as: PartyKind) =>
    act(async () => {
      const { data } = await partyService.create({ kind: as, name });
      onPick({ id: data.id, kind: data.kind, name: data.name });
    });

  const shown = matches?.filter((m) => !exclude.includes(m.id)).slice(0, MAX_RESULTS) ?? [];
  const makes: PartyKind[] = canCreate && name && matches ? (kind ? [kind] : ['person', 'organization']) : [];

  return (
    <div className={styles.section}>
      <SearchField
        label={label}
        placeholder={t('parties.pickPlaceholder', 'Name, phone or number')}
        value={query}
        onChange={setQuery}
        autoFocus
      />
      {matches && shown.length === 0 ? <p className={styles.hint}>{t('parties.pickNone', 'No record matches')}</p> : null}
      <ul className={styles.list}>
        {shown.map((party) => (
          <li key={party.id}>
            <Button
              variant="ghost"
              className={styles.match}
              icon={party.kind === 'person' ? <Person fontSize="inherit" /> : <Business fontSize="inherit" />}
              onPress={() => onPick({ id: party.id, kind: party.kind, name: party.name })}
            >
              <TruncatedText>{party.name}</TruncatedText>
            </Button>
          </li>
        ))}
        {makes.map((as) => (
          <li key={as}>
            <Button
              variant="ghost"
              className={styles.match}
              icon={<Add fontSize="inherit" />}
              isDisabled={busy}
              onPress={() => void create(as)}
            >
              <TruncatedText>
                {as === 'person'
                  ? t('parties.createPerson', { name, defaultValue: 'New person “{{name}}”' })
                  : t('parties.createOrganization', { name, defaultValue: 'New organisation “{{name}}”' })}
              </TruncatedText>
            </Button>
          </li>
        ))}
      </ul>
    </div>
  );
}
