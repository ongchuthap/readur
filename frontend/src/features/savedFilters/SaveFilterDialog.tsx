import { useEffect, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { apiErrorMessage, savedFilterService, type SavedFilter } from '../../services/api';
import { Button, Dialog, Notice, TextField, useToast } from '../../ui';
import type { LibraryQuery } from '../library/urlState';
import { toSaved } from './savedQuery';
import { notifySavedFiltersChanged } from './useSavedFilters';
import styles from './SavedFilters.module.css';

interface SaveFilterDialogProps {
  isOpen: boolean;
  onClose: () => void;
  filters: readonly SavedFilter[];
  /** What to save. Left out when an existing filter only gets another name. */
  query?: LibraryQuery;
  renaming?: SavedFilter;
}

const same = (a: string, b: string) => a.trim().toLocaleLowerCase() === b.trim().toLocaleLowerCase();

/** Gives the filters on screen a name, or a saved filter another one. */
export function SaveFilterDialog({ isOpen, onClose, filters, query, renaming }: SaveFilterDialogProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const [name, setName] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setName(renaming?.name ?? '');
    setError(null);
  }, [isOpen, renaming]);

  // Saving under a name in use changes that filter: the way to keep one up to date.
  const replaced = query ? filters.find((f) => same(f.name, name)) : undefined;

  const save = () => {
    const chosen = name.trim();
    if (renaming) return savedFilterService.update(renaming.id, { name: chosen });
    const saved = toSaved(query as LibraryQuery);
    return replaced
      ? savedFilterService.update(replaced.id, { query: saved })
      : savedFilterService.create({ name: chosen, query: saved });
  };

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    if (!name.trim() || saving) return;
    setSaving(true);
    setError(null);
    try {
      await save();
      notifySavedFiltersChanged();
      onClose();
      toast.show({ title: t('savedFilters.saved', 'Filter saved'), tone: 'success' });
    } catch (err) {
      setError(apiErrorMessage(err) ?? t('savedFilters.saveFailed', 'Could not save the filter'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      onOpenChange={(open) => !open && !saving && onClose()}
      size="sm"
      title={renaming ? t('savedFilters.rename', 'Rename filter') : t('savedFilters.save', 'Save filter')}
      actions={
        <>
          <Button variant="ghost" onPress={onClose} isDisabled={saving}>
            {t('common.actions.cancel')}
          </Button>
          <Button variant="primary" onPress={() => void submit()} isPending={saving} isDisabled={!name.trim()}>
            {replaced ? t('savedFilters.replace', 'Replace') : t('common.actions.save')}
          </Button>
        </>
      }
    >
      <form className={styles.form} onSubmit={(e) => void submit(e)} noValidate>
        <TextField
          label={t('savedFilters.name', 'Name')}
          value={name}
          onChange={setName}
          maxLength={255}
          description={
            renaming
              ? undefined
              : t('savedFilters.hint', 'New documents appear in it as soon as they match')
          }
          autoFocus
        />
        {replaced ? (
          <Notice tone="info">
            {t('savedFilters.replaces', {
              name: replaced.name,
              defaultValue: '“{{name}}” is already saved. It will find these documents instead.',
            })}
          </Notice>
        ) : null}
        {error ? <Notice tone="danger">{error}</Notice> : null}
      </form>
    </Dialog>
  );
}
