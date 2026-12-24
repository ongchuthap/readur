import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { trashService, type Trash, type TrashedDocument } from '../../services/api/trash';
import {
  BoardTable,
  BulkActionBar,
  Button,
  EmptyState,
  IconButton,
  Notice,
  Pagination,
  useToast,
  type BoardColumn,
  type Selection,
} from '../../ui';
import { Delete, RestoreFromTrash } from '../../ui/icons';
import { formatBytes, formatRelative } from '../intake/shared/format';
import { ConfirmDialog } from '../intake/shared/parts';
import { LibraryRail } from '../library/LibraryRail';
import { useSavedFilters } from '../savedFilters';
import { PageHeader } from '../shell';
import { notifyTrashChanged, useRestore } from './useTrash';
import styles from './Trash.module.css';

const PAGE_SIZE = 50;
const DAY_MS = 86_400_000;

const daysLeft = (document: TrashedDocument) =>
  Math.max(0, Math.ceil((Date.parse(document.purge_at) - Date.now()) / DAY_MS));

/** One page of the trash. Only the newest request may change what is shown. */
function useTrashPage(page: number, pageSize: number) {
  const [trash, setTrash] = useState<Trash | null>(null);
  const [state, setState] = useState<'loading' | 'ready' | 'error'>('loading');
  const latest = useRef(0);
  const reload = useCallback(async () => {
    const mine = ++latest.current;
    setState('loading');
    try {
      const { data } = await trashService.list({ limit: pageSize, offset: (page - 1) * pageSize });
      if (mine !== latest.current) return;
      setTrash(data);
      setState('ready');
    } catch {
      if (mine === latest.current) setState('error');
    }
  }, [page, pageSize]);
  useEffect(() => {
    void reload();
    return () => {
      latest.current += 1;
    };
  }, [reload]);
  return { trash, state, reload };
}

/** What to delete for good: these documents, or everything. */
type Purge = TrashedDocument[] | 'everything';

/** Deleted documents: restore them, or delete them for good. */
export default function TrashPage() {
  const { t, i18n } = useTranslation();
  const toast = useToast();
  const restore = useRestore();
  const savedFilters = useSavedFilters();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(PAGE_SIZE);
  const { trash, state, reload } = useTrashPage(page, pageSize);
  const [selection, setSelection] = useState<Selection>(new Set());
  const [purge, setPurge] = useState<Purge | null>(null);
  const [busy, setBusy] = useState(false);

  const rows = trash?.documents ?? [];
  const total = trash?.total ?? 0;
  const selected = selection === 'all' ? rows : rows.filter((d) => selection.has(d.id));

  // The last page can end up empty; the first never says more than it holds.
  const refresh = async () => {
    setSelection(new Set());
    if (page > 1) setPage(1);
    else await reload();
  };

  const bringBack = async (documents: TrashedDocument[]) => {
    setBusy(true);
    await restore(documents.map((d) => d.id));
    await refresh();
    setBusy(false);
  };

  const deleteForGood = async () => {
    if (!purge) return;
    setBusy(true);
    try {
      const { data } = purge === 'everything' ? await trashService.empty() : await trashService.purge(purge.map((d) => d.id));
      toast.show({
        title: t('trash.purged', { count: data.purged, defaultValue: '{{count}} documents deleted for good', defaultValue_one: '1 document deleted for good' }),
        tone: 'success',
      });
      setPurge(null);
      notifyTrashChanged();
      await refresh();
    } catch {
      toast.show({ title: t('trash.purgeFailed', 'Could not delete from the trash'), tone: 'danger' });
    } finally {
      setBusy(false);
    }
  };

  const columns: BoardColumn<TrashedDocument>[] = [
    { id: 'name', label: t('trash.columns.name', 'Name'), isRowHeader: true, render: (d) => d.name },
    { id: 'size', hideOnNarrow: true, label: t('trash.columns.size', 'Size'), align: 'end', width: 110, render: (d) => formatBytes(d.file_size) },
    { id: 'deleted', hideOnNarrow: true, label: t('trash.columns.deleted', 'Deleted'), width: 150, render: (d) => formatRelative(d.deleted_at, i18n.language) },
    {
      id: 'left',
      label: t('trash.columns.left', 'Time left'),
      align: 'end',
      width: 110,
      render: (d) => {
        const count = daysLeft(d);
        return count > 0
          ? t('trash.days', { count, defaultValue: '{{count}} days', defaultValue_one: '1 day' })
          : t('trash.lastDay', 'Last day');
      },
    },
    {
      id: 'actions',
      label: <span className="visually-hidden">{t('trash.columns.actions', 'Actions')}</span>,
      textValue: t('trash.columns.actions', 'Actions'),
      width: 100,
      align: 'end',
      render: (d) => (
        <span className={styles.actions}>
          <IconButton
            size="sm"
            label={t('trash.restoreOne', { name: d.name, defaultValue: 'Restore “{{name}}”' })}
            icon={<RestoreFromTrash fontSize="small" />}
            isDisabled={busy}
            onPress={() => void bringBack([d])}
          />
          <IconButton
            size="sm"
            variant="danger"
            label={t('trash.purgeOne', { name: d.name, defaultValue: 'Delete “{{name}}” for good' })}
            icon={<Delete fontSize="small" />}
            isDisabled={busy}
            onPress={() => setPurge([d])}
          />
        </span>
      ),
    },
  ];

  const purgeCount = purge === 'everything' ? total : (purge?.length ?? 0);
  return (
    <div className={styles.withRail}>
      <LibraryRail savedFilters={savedFilters} current={null} />
      <div className={styles.page}>
        <PageHeader
          title={t('trash.title', 'Trash')}
          figure={total > 0 ? <span>{formatBytes(trash?.total_size)}</span> : undefined}
          actions={
            total > 0 ? (
              <Button variant="danger" onPress={() => setPurge('everything')}>
                {t('trash.empty', 'Empty trash')}
              </Button>
            ) : undefined
          }
        />
        {state === 'error' ? (
          <Notice
            tone="danger"
            title={t('trash.loadFailed', 'Could not load the trash')}
            action={
              <Button size="sm" variant="ghost" onPress={() => void reload()}>
                {t('common.actions.retry')}
              </Button>
            }
          />
        ) : (
          <BoardTable
            aria-label={t('trash.title', 'Trash')}
            columns={columns}
            rows={rows}
            getRowId={(d) => d.id}
            selectionMode="multiple"
            selectedKeys={selection}
            onSelectionChange={setSelection}
            isLoading={state === 'loading' && trash === null}
            emptyState={
              <EmptyState
                headingAs="h2"
                icon={<Delete fontSize="inherit" />}
                title={t('trash.nothing', 'The trash is empty')}
                description={
                  trash?.keep_days
                    ? t('trash.nothingHint', {
                        count: trash.keep_days,
                        defaultValue: 'Deleted documents stay here for {{count}} days.',
                        defaultValue_one: 'Deleted documents stay here for one day.',
                      })
                    : undefined
                }
              />
            }
          />
        )}
        {total > pageSize ? (
          <Pagination
            page={page}
            pageSize={pageSize}
            total={total}
            onChange={(next, size) => {
              setPage(size === pageSize ? next : 1);
              setPageSize(size);
              setSelection(new Set());
            }}
          />
        ) : null}
        <BulkActionBar
          count={selected.length}
          onClear={() => setSelection(new Set())}
          actions={[
            {
              id: 'restore',
              label: t('trash.restore', 'Restore'),
              icon: <RestoreFromTrash fontSize="small" />,
              isDisabled: busy,
              onPress: () => void bringBack(selected),
            },
            {
              id: 'purge',
              label: t('trash.purge', 'Delete for good'),
              icon: <Delete fontSize="small" />,
              tone: 'danger',
              isDisabled: busy,
              onPress: () => setPurge(selected),
            },
          ]}
        />
        <ConfirmDialog
          isOpen={purge !== null}
          onOpenChange={(open) => !open && !busy && setPurge(null)}
          title={
            purge === 'everything'
              ? t('trash.emptyTitle', 'Empty the trash?')
              : t('trash.purgeTitle', { count: purgeCount, defaultValue: 'Delete {{count}} documents for good?', defaultValue_one: 'Delete this document for good?' })
          }
          confirmLabel={purge === 'everything' ? t('trash.empty', 'Empty trash') : t('trash.purge', 'Delete for good')}
          isPending={busy}
          onConfirm={deleteForGood}
        >
          <p>
            {purge === 'everything'
              ? t('trash.emptyBody', {
                  count: purgeCount,
                  defaultValue: '{{count}} documents are deleted with their files. This cannot be undone.',
                  defaultValue_one: 'One document is deleted with its file. This cannot be undone.',
                })
              : t('trash.forever', 'The files are deleted too. This cannot be undone.')}
          </p>
        </ConfirmDialog>
      </div>
    </div>
  );
}
