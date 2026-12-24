import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { savedFilterService, type SavedFilter } from '../../services/api';
import { Button, Dialog, IconButton, Menu, MenuItem, MenuTrigger, useToast } from '../../ui';
import { MoreVert } from '../../ui/icons';
import { SaveFilterDialog } from './SaveFilterDialog';
import { newRulePath } from './savedQuery';
import { notifySavedFiltersChanged } from './useSavedFilters';

/** The menu of a saved filter's page: rename it, forget it, or have something done to what it finds. */
export function SavedFilterActions({ filter, filters }: { filter: SavedFilter; filters: SavedFilter[] }) {
  const { t } = useTranslation();
  const toast = useToast();
  const navigate = useNavigate();
  const [open, setOpen] = useState<'rename' | 'delete' | null>(null);
  const [busy, setBusy] = useState(false);

  const remove = async () => {
    setBusy(true);
    try {
      await savedFilterService.delete(filter.id);
      setOpen(null);
      notifySavedFiltersChanged();
      toast.show({ title: t('savedFilters.deleted', 'Filter deleted'), tone: 'success' });
    } catch {
      toast.show({ title: t('savedFilters.deleteFailed', 'Could not delete the filter'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <MenuTrigger>
        <IconButton label={t('savedFilters.actions', 'Filter actions')} icon={<MoreVert fontSize="small" />} />
        <Menu
          onAction={(key) => (key === 'rule' ? navigate(newRulePath(filter.query)) : setOpen(key as 'rename' | 'delete'))}
        >
          <MenuItem id="rename">{t('savedFilters.rename', 'Rename filter')}</MenuItem>
          <MenuItem id="rule">{t('savedFilters.makeRule', 'Make a rule from it')}</MenuItem>
          <MenuItem id="delete" danger>
            {t('savedFilters.delete', 'Delete filter')}
          </MenuItem>
        </Menu>
      </MenuTrigger>
      <SaveFilterDialog
        isOpen={open === 'rename'}
        onClose={() => setOpen(null)}
        filters={filters}
        renaming={filter}
      />
      <Dialog
        role="alertdialog"
        size="sm"
        isOpen={open === 'delete'}
        onOpenChange={(next) => !next && !busy && setOpen(null)}
        title={t('savedFilters.deleteTitle', { name: filter.name, defaultValue: 'Delete “{{name}}”?' })}
        actions={
          <>
            <Button variant="ghost" onPress={() => setOpen(null)} isDisabled={busy}>
              {t('common.actions.cancel')}
            </Button>
            <Button variant="danger-solid" onPress={() => void remove()} isPending={busy}>
              {t('savedFilters.delete', 'Delete filter')}
            </Button>
          </>
        }
      >
        {t('savedFilters.deleteBody', 'Only the filter goes. The documents it finds are kept.')}
      </Dialog>
    </>
  );
}
