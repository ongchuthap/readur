import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { likenessService, type NearDuplicate } from '../../services/api';
import { BoardTable, Button, Pagination, type BoardColumn } from '../../ui';
import { useLoader } from '../intake/shared/useLoader';
import { DOCUMENTS_CHANGED_EVENT } from '../shell/documentEvents';
import { ComparePairDialog } from './ComparePairDialog';
import { addedAt } from './facts';
import styles from './Likeness.module.css';

const PAGE_SIZE = 25;

/** Pairs that may be one paper stored twice, each to be compared and answered. */
export function NearDuplicatesList() {
  const { t, i18n } = useTranslation();
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(PAGE_SIZE);
  const [comparing, setComparing] = useState<NearDuplicate | null>(null);
  const { data, reload } = useLoader(
    async () => (await likenessService.pairs(pageSize, (page - 1) * pageSize)).data,
    [page, pageSize],
  );

  useEffect(() => {
    const onChanged = () => void reload();
    window.addEventListener(DOCUMENTS_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(DOCUMENTS_CHANGED_EVENT, onChanged);
  }, [reload]);

  // The last answer on a page empties it.
  const emptied = data !== undefined && data.pairs.length === 0 && page > 1;
  useEffect(() => {
    if (emptied) setPage((now) => now - 1);
  }, [emptied]);

  if (!data || (data.total === 0 && data.pending === 0)) return null;

  const key = (pair: NearDuplicate) => `${pair.first.id}:${pair.second.id}`;
  const title = t('likeness.maybeSame', 'Perhaps the same paper');
  const columns: BoardColumn<NearDuplicate>[] = [
    { id: 'first', label: t('likeness.first', 'Stored first'), render: (p) => p.first.name },
    { id: 'second', label: t('likeness.second', 'Stored later'), render: (p) => p.second.name },
    {
      id: 'added',
      hideOnNarrow: true,
      label: t('intake.duplicates.col.added', 'Added'),
      mono: true,
      width: 170,
      render: (p) => addedAt(p.second, i18n.language),
    },
    {
      id: 'actions',
      label: <span className="visually-hidden">{t('intake.duplicates.col.actions', 'Actions')}</span>,
      textValue: t('intake.duplicates.col.actions', 'Actions'),
      align: 'end',
      width: 120,
      render: (p) => (
        <Button
          size="sm"
          variant="ghost"
          aria-label={t('likeness.comparePair', {
            first: p.first.name,
            second: p.second.name,
            defaultValue: 'Compare {{first}} with {{second}}',
          })}
          onPress={() => setComparing(p)}
        >
          {t('likeness.compare', 'Compare')}
        </Button>
      ),
    },
  ];
  return (
    <section className={styles.list} aria-label={title}>
      <h3 className={styles.heading}>{title}</h3>
      {data.pending > 0 ? (
        <p className={styles.meta} role="status">
          {t('likeness.pending', {
            count: data.pending,
            defaultValue: '{{count}} documents are still to be compared',
          })}
        </p>
      ) : null}
      {data.pairs.length > 0 ? (
        <BoardTable
          aria-label={title}
          columns={columns}
          rows={data.pairs}
          getRowId={key}
          onRowAction={(id) => setComparing(data.pairs.find((p) => key(p) === id) ?? null)}
        />
      ) : null}
      {data.total > pageSize ? (
        <Pagination
          page={page}
          pageSize={pageSize}
          total={data.total}
          onChange={(next, size) => {
            setPage(next);
            setPageSize(size);
          }}
        />
      ) : null}
      <ComparePairDialog
        pair={comparing && [comparing.first, comparing.second]}
        onClose={() => setComparing(null)}
        onDecided={() => void reload()}
      />
    </section>
  );
}
