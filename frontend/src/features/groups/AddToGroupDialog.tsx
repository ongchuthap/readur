import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { groupService } from '../../services/api';
import { Button, Dialog, useToast } from '../../ui';
import { CreateNewFolder } from '../../ui/icons';
import { GroupDialog } from './GroupDialog';
import { GroupSelect } from './GroupSelect';
import { notifyGroupsChanged, useGroups } from './useGroups';
import styles from './Groups.module.css';

export interface AddToGroupDialogProps {
  isOpen: boolean;
  onClose: () => void;
  documentIds: string[];
  onAdded?: () => void;
}

/** Files documents in a group as shortcuts, creating the group on the way if need be. */
export function AddToGroupDialog({ isOpen, onClose, documentIds, onAdded }: AddToGroupDialogProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const groups = useGroups() ?? [];
  const [picked, setPicked] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (isOpen) setPicked(null);
  }, [isOpen]);

  const add = async () => {
    if (!picked) return;
    setBusy(true);
    try {
      await groupService.addDocuments(picked, documentIds);
      notifyGroupsChanged();
      const name = groups.find((g) => g.id === picked)?.name ?? '';
      toast.show({ title: t('groups.added', { name, defaultValue: 'Added to “{{name}}”' }), tone: 'success' });
      onAdded?.();
      onClose();
    } catch {
      toast.show({ title: t('groups.addFailed', 'Could not add to the group'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Dialog
        isOpen={isOpen}
        onOpenChange={(open) => !open && !busy && onClose()}
        size="sm"
        title={t('groups.addTitle', 'Add to group')}
        actions={
          <>
            <Button variant="ghost" onPress={onClose} isDisabled={busy}>
              {t('common.actions.cancel')}
            </Button>
            <Button variant="primary" onPress={() => void add()} isPending={busy} isDisabled={!picked}>
              {t('groups.add', 'Add')}
            </Button>
          </>
        }
      >
        <div className={styles.form}>
          <p className={styles.hint}>
            {t('groups.shortcutHint', 'A group holds shortcuts. The document itself exists only once, however many groups it is in.')}
          </p>
          <GroupSelect label={t('groups.group', 'Group')} groups={groups} value={picked} onChange={setPicked} />
          <Button className={styles.start} size="sm" variant="ghost" icon={<CreateNewFolder fontSize="inherit" />} onPress={() => setCreating(true)}>
            {t('groups.new', 'New group')}
          </Button>
        </div>
      </Dialog>
      <GroupDialog
        isOpen={creating}
        onClose={() => setCreating(false)}
        groups={groups}
        defaultParent={picked}
        onSaved={(group) => setPicked(group.id)}
      />
    </>
  );
}
