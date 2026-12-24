import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { FactDocument, PartyRef } from '../../types/generated';
import { Button, TruncatedText } from '../../ui';
// Not the folder's index: it loads this feature.
import { LinkDocumentDialog } from '../document/overview/LinkDocumentDialog';
import { PartyPicker } from './PartyPicker';
import styles from './Parties.module.css';

interface DocumentChoiceProps {
  label: string;
  document: FactDocument | null;
  onChange: (document: FactDocument | null) => void;
}

/** A document that says so, chosen from the library. */
export function DocumentChoice({ label, document, onChange }: DocumentChoiceProps) {
  const { t } = useTranslation();
  const [picking, setPicking] = useState(false);
  return (
    <div className={styles.head}>
      <span className={styles.rowMain}>
        <span className={styles.label}>{label}</span>
        {document ? <TruncatedText>{document.name}</TruncatedText> : null}
      </span>
      {document ? (
        <Button size="sm" variant="ghost" onPress={() => onChange(null)}>
          {t('parties.removeDocument', 'Remove')}
        </Button>
      ) : (
        <Button size="sm" variant="ghost" onPress={() => setPicking(true)}>
          {t('parties.chooseDocument', 'Choose document')}
        </Button>
      )}
      <LinkDocumentDialog
        isOpen={picking}
        onClose={() => setPicking(false)}
        title={t('parties.chooseDocument', 'Choose document')}
        exclude={[]}
        onPick={(id, name) => {
          onChange({ id, name });
          setPicking(false);
        }}
      />
    </div>
  );
}

interface PartyChoiceProps {
  label: string;
  /** The record this is on. */
  not: string;
  party: PartyRef | null;
  onChange: (party: PartyRef | null) => void;
}

/** Another person or organisation, found by name or made. */
export function PartyChoice({ label, not, party, onChange }: PartyChoiceProps) {
  const { t } = useTranslation();
  return party ? (
    <div className={styles.head}>
      <span className={styles.value}>{party.name}</span>
      <Button size="sm" variant="ghost" onPress={() => onChange(null)}>
        {t('parties.change', 'Change')}
      </Button>
    </div>
  ) : (
    <PartyPicker label={label} exclude={[not]} canCreate onPick={onChange} />
  );
}
