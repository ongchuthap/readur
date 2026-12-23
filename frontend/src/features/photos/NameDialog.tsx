import { useTranslation } from 'react-i18next';
import { faceService } from '../../services/api';
import type { PartyRef } from '../../types/generated';
import { Avatar, Button, Dialog } from '../../ui';
import { notifyPartiesChanged } from '../parties/events';
import { PartyPicker } from '../parties/PartyPicker';
import { useFace } from './Picture';
import { usePhotoChange } from './usePhotoData';
import styles from './Photos.module.css';

export interface NameDialogProps {
  /** Null while it is closed. */
  group: { id: string; cover: string; person?: PartyRef | null } | null;
  onClose: () => void;
  /** The person was given: photos of them are under their record now. */
  onNamed?: (person: PartyRef) => void;
}

/** Says who a face is: a record there is, or a new one. */
export function NameDialog({ group, onClose, onNamed }: NameDialogProps) {
  const { t } = useTranslation();
  const { run, busy } = usePhotoChange();
  const face = useFace(group?.cover);

  const name = async (person: PartyRef) => {
    if (!group || busy) return;
    if (await run(() => faceService.change(group.id, { party_id: person.id }))) {
      notifyPartiesChanged();
      onNamed?.(person);
      onClose();
    }
  };
  const unname = async () => {
    if (group && (await run(() => faceService.change(group.id, { remove_name: true })))) {
      notifyPartiesChanged();
      onClose();
    }
  };

  return (
    <Dialog
      isOpen={group !== null}
      onOpenChange={(open) => !open && onClose()}
      size="sm"
      title={t('photos.whoTitle', 'Who is this?')}
      actions={
        <>
          {group?.person ? (
            <Button variant="danger" isDisabled={busy} onPress={() => void unname()}>
              {t('photos.removeName', 'Remove name')}
            </Button>
          ) : null}
          <Button variant="ghost" onPress={onClose}>
            {t('common.actions.cancel')}
          </Button>
        </>
      }
    >
      <div className={styles.stack}>
        <span className={styles.who}>
          <Avatar size="lg" name={group?.person?.name ?? t('photos.unnamed', 'No name yet')} src={face} />
          <span className={styles.hint}>
            {t('photos.whoHint', 'Their photos are added to the person’s record, and new ones are recognised.')}
          </span>
        </span>
        <PartyPicker
          label={t('photos.person', 'Person')}
          kind="person"
          canCreate
          exclude={group?.person ? [group.person.id] : []}
          onPick={(person) => void name(person)}
        />
      </div>
    </Dialog>
  );
}
