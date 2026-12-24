import { useState } from 'react';
import { FileTrigger } from 'react-aria-components';
import { useTranslation } from 'react-i18next';
import { libraryCheckService, type LibraryFinding } from '../../../services/api/libraryCheck';
import { BoardTable, BulkActionBar, Button, StatusMark, useToast, type BoardColumn, type Selection } from '../../../ui';
import { Check } from '../../../ui/icons';
import { useDocumentDrawer } from '../../document/drawer/DocumentDrawerContext';
import shared from '../shared/shared.module.css';
import styles from './LibraryCheck.module.css';

interface BrokenFilesProps {
  findings: LibraryFinding[];
  onChanged: () => Promise<void>;
}

/** A file that is there and can be read may be fine though it changed. */
const canBeKept = (f: LibraryFinding) => f.kind === 'damaged' && f.found_size !== null;

/** Documents whose file is missing or damaged, and what can be done about each. */
export function BrokenFiles({ findings, onChanged }: BrokenFilesProps) {
  const { t } = useTranslation();
  const toast = useToast();
  const drawer = useDocumentDrawer();
  const [busy, setBusy] = useState<string | null>(null);
  const [selection, setSelection] = useState<Selection>(new Set());
  const kept = findings.filter((f) => canBeKept(f) && (selection === 'all' || selection.has(f.id)));

  const repair = async (finding: LibraryFinding, work: () => Promise<unknown>, done: string, failed: string, whyRefused?: string) => {
    setBusy(finding.id);
    try {
      await work();
      toast.show({ title: done, tone: 'success' });
      await onChanged();
    } catch (error) {
      const refused = (error as { response?: { status?: number } }).response?.status === 400;
      toast.show({ title: failed, description: refused ? whyRefused : undefined, tone: 'danger' });
    } finally {
      setBusy(null);
    }
  };

  const putBack = (finding: LibraryFinding, files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    void repair(
      finding,
      () => libraryCheckService.replace(finding.id, file),
      t('libraryCheck.replaced', 'The file is back'),
      t('libraryCheck.replaceFailed', 'Could not put the file back'),
      t('libraryCheck.anotherFile', 'This is another file. It must be the one that was added at first.'),
    );
  };

  // One after another: each file is read in full.
  const keepSelected = async () => {
    setBusy('selected');
    let done = 0;
    for (const finding of kept) {
      try {
        await libraryCheckService.accept(finding.id);
        done += 1;
      } catch {
        /* it stays on the list */
      }
    }
    toast.show(
      done === kept.length
        ? { title: t('libraryCheck.accepted', 'Kept as it is'), tone: 'success' }
        : { title: t('libraryCheck.acceptFailed', 'Could not keep the file as it is'), tone: 'danger' },
    );
    setSelection(new Set());
    setBusy(null);
    await onChanged();
  };

  const why = (finding: LibraryFinding) => {
    if (finding.kind === 'missing') return t('libraryCheck.missingWhy', 'The file is not where it was stored');
    return finding.found_size === null
      ? t('libraryCheck.unreadableWhy', 'The file cannot be read')
      : t('libraryCheck.damagedWhy', 'The file is not the one that was added any more');
  };

  const columns: BoardColumn<LibraryFinding>[] = [
    { id: 'name', label: t('libraryCheck.columns.name', 'Name'), isRowHeader: true, render: (f) => f.name },
    {
      id: 'problem',
      label: t('libraryCheck.columns.problem', 'Problem'),
      width: 130,
      render: (f) => (
        <StatusMark
          state="failed"
          size="sm"
          label={f.kind === 'missing' ? t('libraryCheck.missing', 'Missing') : t('libraryCheck.damaged', 'Damaged')}
          reason={why(f)}
        />
      ),
    },
    {
      id: 'actions',
      label: <span className="visually-hidden">{t('libraryCheck.columns.actions', 'Actions')}</span>,
      textValue: t('libraryCheck.columns.actions', 'Actions'),
      width: 290,
      align: 'end',
      render: (f) => (
        <span className={styles.actions}>
          {canBeKept(f) ? (
            <Button
              size="sm"
              variant="ghost"
              isDisabled={busy !== null}
              aria-label={t('libraryCheck.acceptName', { name: f.name, defaultValue: 'Keep “{{name}}” as it is' })}
              onPress={() =>
                void repair(
                  f,
                  () => libraryCheckService.accept(f.id),
                  t('libraryCheck.accepted', 'Kept as it is'),
                  t('libraryCheck.acceptFailed', 'Could not keep the file as it is'),
                )
              }
            >
              {t('libraryCheck.accept', 'Keep as it is')}
            </Button>
          ) : null}
          <FileTrigger onSelect={(files) => putBack(f, files)}>
            <Button
              size="sm"
              isPending={busy === f.id}
              isDisabled={busy !== null}
              aria-label={t('libraryCheck.replaceName', { name: f.name, defaultValue: 'Choose the file for “{{name}}”' })}
            >
              {t('libraryCheck.replace', 'Choose the file')}
            </Button>
          </FileTrigger>
        </span>
      ),
    },
  ];

  return (
    <section>
      <h3 className={shared.subheading}>{t('libraryCheck.broken', 'Files to look at')}</h3>
      <p className={shared.sectionIntro}>
        {t('libraryCheck.replaceHint', 'Have the file somewhere else? Choose it, and it is put back in place. It must be the same file.')}
      </p>
      <BoardTable
        aria-label={t('libraryCheck.broken', 'Files to look at')}
        columns={columns}
        rows={findings}
        getRowId={(f) => f.id}
        selectionMode={findings.some(canBeKept) ? 'multiple' : 'none'}
        selectedKeys={selection}
        onSelectionChange={setSelection}
        onRowAction={(id) => {
          const document = findings.find((f) => f.id === id)?.document_id;
          if (document) drawer.open(document);
        }}
      />
      <BulkActionBar
        count={kept.length}
        onClear={() => setSelection(new Set())}
        actions={[
          {
            id: 'accept',
            label: t('libraryCheck.accept', 'Keep as it is'),
            icon: <Check fontSize="small" />,
            isDisabled: busy !== null,
            onPress: () => void keepSelected(),
          },
        ]}
      />
    </section>
  );
}
