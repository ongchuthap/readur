import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { PartyKind, PartySummary } from '../../types/generated';
import { BoardTable, Button, EmptyState, Pagination, SearchField, TruncatedText, type BoardColumn } from '../../ui';
import { Business, Person } from '../../ui/icons';
import { formatRelativeTime } from '../../lib/relativeTime';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import { LoadFailed } from './LoadFailed';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

const SEARCH_DELAY_MS = 250;
const PAGE_SIZE = 50;

interface PartyListProps {
  kind: PartyKind;
  onOpen: (id: string) => void;
  onCreate: () => void;
  onImport: () => void;
}

/** The records of one kind, found by any name or number on them. */
export function PartyList({ kind, onOpen, onCreate, onImport }: PartyListProps) {
  const { t } = useTranslation();
  const [text, setText] = useState('');
  const [query, setQuery] = useState('');
  const [page, setPage] = useState(1);
  useEffect(() => {
    const timer = setTimeout(() => {
      setQuery(text.trim());
      setPage(1);
    }, SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  }, [text]);
  const { data, failed, reload } = useLoaded(`${kind} ${page} ${query}`, () =>
    partyService.list({ kind, query: query || undefined, limit: PAGE_SIZE, offset: (page - 1) * PAGE_SIZE }),
  );
  const columns = useColumns(kind);
  const isPerson = kind === 'person';

  if (failed && !data) return <LoadFailed onRetry={reload} />;
  const isFirstRun = data?.total === 0 && !query;
  return (
    <div className={styles.stack}>
      {isFirstRun ? null : (
        <SearchField
          className={styles.search}
          aria-label={t('parties.search', 'Search records')}
          placeholder={t('parties.searchPlaceholder', 'Name, phone, email or ID number')}
          value={text}
          onChange={setText}
        />
      )}
      <BoardTable
        aria-label={isPerson ? t('parties.people', 'People') : t('parties.organizations', 'Organisations')}
        columns={columns}
        rows={data?.parties ?? []}
        getRowId={(p) => p.id}
        onRowAction={onOpen}
        isLoading={!data}
        emptyState={
          isFirstRun ? (
            <EmptyState
              icon={isPerson ? <Person fontSize="inherit" /> : <Business fontSize="inherit" />}
              title={isPerson ? t('parties.noPeople', 'No people yet') : t('parties.noOrganizations', 'No organisations yet')}
              description={t(
                'parties.emptyHint',
                'Names found in analysed documents wait under “To decide”. You can also import an address book or add a record yourself.',
              )}
              action={
                <span className={styles.actions}>
                  <Button onPress={onImport}>{t('parties.import', 'Import address book')}</Button>
                  <Button variant="ghost" onPress={onCreate}>
                    {isPerson ? t('parties.newPerson', 'New person') : t('parties.newOrganization', 'New organisation')}
                  </Button>
                </span>
              }
            />
          ) : (
            <EmptyState title={t('parties.pickNone', 'No record matches')} />
          )
        }
      />
      {data && data.total > PAGE_SIZE ? (
        <Pagination page={page} pageSize={PAGE_SIZE} total={data.total} onChange={setPage} pageSizeOptions={[PAGE_SIZE]} />
      ) : null}
    </div>
  );
}

function useColumns(kind: PartyKind): BoardColumn<PartySummary>[] {
  const { t, i18n } = useTranslation();
  const faces = useFaces();
  const isPerson = kind === 'person';
  const life: BoardColumn<PartySummary> = {
    id: 'life',
    label: t('parties.born', 'Born'),
    width: 190,
    hideOnNarrow: true,
    foldValue: () => null,
    render: (p) => (p.death_date ? `${p.birth_date ?? '?'} – ${p.death_date}` : (p.birth_date ?? '')),
  };
  return [
    {
      id: 'name',
      label: t('parties.name', 'Name'),
      isRowHeader: true,
      render: (p) => (
        <span className={styles.name}>
          <FaceAvatar name={p.name} kind={p.kind} faceId={faces.get(p.id)} />
          <TruncatedText>{p.name}</TruncatedText>
        </span>
      ),
    },
    {
      id: 'description',
      label: isPerson ? t('parties.job', 'Job') : t('parties.type', 'Type'),
      hideOnNarrow: true,
      fold: 'meta',
      foldValue: (p) => p.description ?? '',
      render: (p) => (p.description ? <TruncatedText>{p.description}</TruncatedText> : ''),
    },
    ...(isPerson ? [life] : []),
    {
      id: 'documents',
      label: t('parties.documents', 'Documents'),
      width: 110,
      align: 'end',
      hideOnNarrow: true,
      foldValue: (p) => t('parties.documentCount', { count: p.document_count, defaultValue: '{{count}} documents' }),
      render: (p) => p.document_count,
    },
    {
      id: 'updated',
      label: t('parties.updated', 'Updated'),
      width: 150,
      align: 'end',
      hideOnNarrow: true,
      foldValue: () => null,
      render: (p) => formatRelativeTime(p.updated_at, { locale: i18n.language }),
    },
  ];
}
