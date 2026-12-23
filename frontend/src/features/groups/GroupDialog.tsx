import { useEffect, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, groupService, type DocumentGroup } from '../../services/api';
import { Button, Dialog, Notice, TextField } from '../../ui';
import { GroupSelect } from './GroupSelect';
import { ancestorIds } from './groupTree';
import { notifyGroupsChanged } from './useGroups';
import styles from './Groups.module.css';

export interface GroupDialogProps {
  isOpen: boolean;
  onClose: () => void;
  groups: readonly DocumentGroup[];
  /** The group being renamed or moved, or null to create one. */
  editing?: DocumentGroup | null;
  /** Where a new group goes unless changed. */
  defaultParent?: string | null;
  onSaved?: (group: DocumentGroup) => void;
}

/** Creates a group, or renames and moves one. */
export function GroupDialog({ isOpen, onClose, groups, editing = null, defaultParent = null, onSaved }: GroupDialogProps) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [parent, setParent] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setName(editing?.name ?? '');
    setParent(editing ? editing.parent_id : defaultParent);
    setError(null);
  }, [isOpen, editing, defaultParent]);

  // A group cannot go inside itself or anything nested in it.
  const parents = editing ? groups.filter((g) => !ancestorIds(groups, g.id).has(editing.id)) : groups;

  const submit = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!name.trim() || saving) return;
    setSaving(true);
    setError(null);
    try {
      const data = { name: name.trim(), parent_id: parent };
      const res = editing ? await groupService.update(editing.id, data) : await groupService.create(data);
      notifyGroupsChanged();
      onSaved?.(res.data);
      onClose();
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('groups.saveFailed', 'Could not save the group'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !saving && onClose()}
      size="sm"
      title={editing ? t('groups.edit', 'Rename or move group') : t('groups.new', 'New group')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void submit()} isPending={saving} isDisabled={!name.trim()}>
            {editing ? t('common.actions.save') : t('common.actions.create')}
          </Button>
        </>
      }
    >
      <form className={styles.form} onSubmit={(e) => void submit(e)} noValidate>
        <TextField label={t('groups.name', 'Name')} value={name} onChange={setName} maxLength={255} autoFocus />
        <GroupSelect
          label={t('groups.inside', 'Inside')}
          groups={parents}
          value={parent}
          onChange={setParent}
          noneLabel={t('groups.topLevel', 'Top level')}
        />
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </form>
    </Dialog>
  );
}
