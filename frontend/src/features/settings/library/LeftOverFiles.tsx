import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { libraryCheckService, type LibraryFinding } from '../../../services/api/libraryCheck';
import { BoardTable, BulkActionBar, useToast, type BoardColumn, type Selection } from '../../../ui';
import { Delete } from '../../../ui/icons';
import { formatBytes } from '../../intake/shared/format';
import { ConfirmDialog } from '../../intake/shared/parts';
import shared from '../shared/shared.module.css';

interface LeftOverFilesProps {
  findings: LibraryFinding[];
  onChanged: () => Promise<void>;
}

/** Files on the server that belong to no document. Nothing is deleted without being chosen here. */
export function LeftOverFiles({ findings, onChanged }: LeftOverFilesProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const [selection, setSelection] = useState<Selection>(new Set());
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const selected = selection === 'all' ? findings : findings.filter((f) => selection.has(f.id));
  const count = selected.length;

  const remove = async () => {
    setBusy(true);
    try {
      const { data } = await libraryCheckService.removeLeftOver(selected.map((f) => f.id));
      toast.show({
        title: t('libraryCheck.removed', { count: data.removed, defaultValue: '{{count}} files deleted', defaultValue_one: '1 file deleted' }),
        description:
          data.kept > 0
            ? t('libraryCheck.kept', {
                count: data.kept,
                defaultValue: '{{count}} files were kept, because they are in use or new',
                defaultValue_one: 'One file was kept, because it is in use or new',
              })
            : undefined,
        tone: data.removed > 0 ? 'success' : 'info',
      });
      setSelection(new Set());
      setAsking(false);
      await onChanged();
    } catch {
      toast.show({ title: t('libraryCheck.removeFailed', 'Could not delete the files'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  const columns: BoardColumn<LibraryFinding>[] = [
    { id: 'file', label: t('libraryCheck.columns.file', 'File'), isRowHeader: true, render: (f) => f.name },
    { id: 'size', label: t('libraryCheck.columns.size', 'Size'), align: 'end', width: 110, render: (f) => formatBytes(f.found_size) },
  ];

  return (
    <section>
      <h3 className={shared.subheading}>{t('libraryCheck.leftOver', 'Files left over')}</h3>
      <p className={shared.sectionIntro}>
        {t('libraryCheck.leftOverHint', 'They belong to no document, neither in the library nor in the trash.')}
      </p>
      <BoardTable
        aria-label={t('libraryCheck.leftOver', 'Files left over')}
        columns={columns}
        rows={findings}
        getRowId={(f) => f.id}
        density="compact"
        selectionMode="multiple"
        selectedKeys={selection}
        onSelectionChange={setSelection}
      />
      <BulkActionBar
        count={count}
        onClear={() => setSelection(new Set())}
        actions={[
          {
            id: 'remove',
            label: t('libraryCheck.remove', 'Delete'),
            icon: <Delete fontSize="small" />,
            tone: 'danger',
            onPress: () => setAsking(true),
          },
        ]}
      />
      <ConfirmDialog
        isOpen={asking}
        onOpenChange={(open) => !busy && setAsking(open)}
        title={t('libraryCheck.removeTitle', { count, defaultValue: 'Delete {{count}} files left over?', defaultValue_one: 'Delete this file left over?' })}
        confirmLabel={t('libraryCheck.remove', 'Delete')}
        isPending={busy}
        onConfirm={remove}
      >
        <p>{t('libraryCheck.removeBody', 'They are deleted from the server. This cannot be undone.')}</p>
      </ConfirmDialog>
    </section>
  );
}
