import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Dialog as RACDialog } from 'react-aria-components';
import { relationService } from '../../services/api';
import type { PartyKind } from '../../types/generated';
import { Button, Popover, PopoverTrigger, TruncatedText } from '../../ui';
import { ExpandMore } from '../../ui/icons';
import { PartyPicker } from '../parties/PartyPicker';
import { useLoaded } from '../parties/useLoaded';
import styles from './Relations.module.css';

/** Who it is, also when it is only a name nobody confirmed. */
export function useParty(id: string | null) {
  return useLoaded(id, async () => ({ data: (await relationService.around(id as string, { limit: 1 })).data.center }));
}

export interface WhoProps {
  label: string;
  /** Whom it says now. */
  name?: string | null;
  kind?: PartyKind;
  exclude?: readonly string[];
  onPick: (id: string) => void;
}

/** Names the one a view is about, and picks another. */
export function Who({ label, name, kind, exclude, onPick }: WhoProps) {
  const { t } = useTranslation();
  const [isOpen, setOpen] = useState(false);
  return (
    <PopoverTrigger isOpen={isOpen} onOpenChange={setOpen}>
      <Button className={styles.who} aria-label={name ? `${label}: ${name}` : label}>
        <TruncatedText>{name ?? t('relations.choose', 'Choose somebody')}</TruncatedText>
        <ExpandMore fontSize="small" />
      </Button>
      <Popover placement="bottom start">
        <RACDialog className={styles.whoForm} aria-label={label}>
          <PartyPicker
            label={label}
            kind={kind}
            exclude={exclude}
            onPick={(party) => {
              setOpen(false);
              onPick(party.id);
            }}
          />
        </RACDialog>
      </Popover>
    </PopoverTrigger>
  );
}
