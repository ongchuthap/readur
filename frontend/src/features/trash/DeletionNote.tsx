import { useTranslation } from 'react-i18next';
import { useTrashSummary } from './useTrash';

/** What becomes of documents that are deleted, for a dialog that asks about it. */
export function DeletionNote() {
  const { t } = useTranslation();
  const trash = useTrashSummary();
  if (trash?.keepDays === 0) {
    return <>{t('trash.forever', 'The files are deleted too. This cannot be undone.')}</>;
  }
  return (
    <>
      {trash
        ? t('trash.kept', {
            count: trash.keepDays,
            defaultValue: 'Goes to the trash, where it can be restored for {{count}} days.',
            defaultValue_one: 'Goes to the trash, where it can be restored for one day.',
          })
        : t('trash.keptAWhile', 'Goes to the trash, where it can be restored.')}
    </>
  );
}
