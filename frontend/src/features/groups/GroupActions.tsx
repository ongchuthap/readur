import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { groupService, type DocumentGroup } from '../../services/api';
import { Button, Dialog, IconButton, Menu, MenuItem, MenuTrigger, useToast } from '../../ui';
import { MoreVert } from '../../ui/icons';
import { GroupDialog } from './GroupDialog';
import { notifyGroupsChanged } from './useGroups';

export interface GroupActionsProps {
  group: DocumentGroup;
  groups: readonly DocumentGroup[];
  /** After the group on screen was deleted. */
  onDeleted: () => void;
}

/** The menu of a group's page: new group inside, rename or move, delete. */
export function GroupActions({ group, groups, onDeleted }: GroupActionsProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const [open, setOpen] = useState<'new' | 'edit' | 'delete' | null>(null);
  const [busy, setBusy] = useState(false);

  const remove = async () => {
    setBusy(true);
    try {
      await groupService.delete(group.id);
      setOpen(null);
      onDeleted();
      notifyGroupsChanged();
      toast.show({ title: t('groups.deleted', 'Group deleted'), tone: 'success' });
    } catch {
      toast.show({ title: t('groups.deleteFailed', 'Could not delete the group'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <MenuTrigger>
        <IconButton label={t('groups.actions', 'Group actions')} icon={<MoreVert fontSize="small" />} />
        <Menu onAction={(key) => setOpen(key as 'new' | 'edit' | 'delete')}>
          <MenuItem id="new">{t('groups.newInside', 'New group inside')}</MenuItem>
          <MenuItem id="edit">{t('groups.edit', 'Rename or move group')}</MenuItem>
          <MenuItem id="delete" danger>
            {t('groups.delete', 'Delete group')}
          </MenuItem>
        </Menu>
      </MenuTrigger>
      <GroupDialog
        isOpen={open === 'new' || open === 'edit'}
        onClose={() => setOpen(null)}
        groups={groups}
        editing={open === 'edit' ? group : null}
        defaultParent={group.id}
      />
      <Dialog
        role="alertdialog"
        size="sm"
        isOpen={open === 'delete'}
        onOpenChange={(next) => !next && !busy && setOpen(null)}
        title={t('groups.deleteTitle', { name: group.name, defaultValue: 'Delete “{{name}}”?' })}
        actions={
          <>
            <Button variant="ghost" onPress={() => setOpen(null)} isDisabled={busy}>
              {t('common.actions.cancel')}
            </Button>
            <Button variant="danger-solid" onPress={() => void remove()} isPending={busy}>
              {t('groups.delete', 'Delete group')}
            </Button>
          </>
        }
      >
        {t('groups.deleteBody', 'Groups nested in it go too. The documents are kept; only their shortcuts here are removed.')}
      </Dialog>
    </>
  );
}
