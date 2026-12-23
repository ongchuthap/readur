import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { PartyKind, PartySummary } from '../../types/generated';
import {
  BoardTable,
  Button,
  EmptyState,
  IconButton,
  Menu,
  MenuItem,
  MenuTrigger,
  Notice,
  Pagination,
  SearchField,
  Skeleton,
  Tab,
  TabList,
  TabPanel,
  Tabs,
  TruncatedText,
  useToast,
  type BoardColumn,
} from '../../ui';
import { Add, Business, MoreVert, Person } from '../../ui/icons';
import { formatRelativeTime } from '../../lib/relativeTime';
import { PageHeader } from '../shell';
import { FaceAvatar } from '../photos/RecordPhotos';
import { useNamedPeople } from '../photos/usePhotoData';
import { useCatalogue } from './catalogue';
import { usePartyDrawer } from './party';
import { CreateDialog, ImportDialog } from './PartyDialogs';
import { PartyDrawer } from './PartyDrawer';
import { ReviewQueue, waiting } from './ReviewQueue';
import { UpcomingDates } from './UpcomingDates';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

const VIEWS = ['list', 'review', 'dates'] as const;
type View = (typeof VIEWS)[number];
const SEARCH_DELAY_MS = 250;
const PAGE_SIZE = 50;

/** People, or organisations: the list, what waits for a decision, and the dates coming up. */
export function PartiesPage({ kind }: { kind: PartyKind }) {
  const { t } = useTranslation();
  const toast = useToast();
  const catalogue = useCatalogue();
  const drawer = usePartyDrawer();
  const [params, setParams] = useSearchParams();
  const view: View = VIEWS.find((v) => v === params.get('view')) ?? 'list';
  const [creating, setCreating] = useState(false);
  const [importing, setImporting] = useState(false);
  const review = useLoaded(kind, () => partyService.review(kind));
  const count = review.data ? waiting(review.data) : 0;
  const isPerson = kind === 'person';

  const download = async (format: 'vcard' | 'csv') => {
    try {
      const { data } = await partyService.export(kind, format);
      const link = document.createElement('a');
      link.href = URL.createObjectURL(data);
      link.download = `${isPerson ? 'people' : 'organizations'}.${format === 'csv' ? 'csv' : 'vcf'}`;
      link.click();
      URL.revokeObjectURL(link.href);
    } catch {
      toast.show({ title: t('parties.exportFailed', 'Could not export the records'), tone: 'danger' });
    }
  };

  return (
    <div className={styles.page}>
      <PageHeader
        title={isPerson ? t('parties.people', 'People') : t('parties.organizations', 'Organisations')}
        actions={
          <>
            <MenuTrigger>
              <IconButton label={t('parties.more', 'More actions')} icon={<MoreVert fontSize="small" />} />
              <Menu
                aria-label={t('parties.more', 'More actions')}
                onAction={(key) => (key === 'import' ? setImporting(true) : void download(key as 'vcard' | 'csv'))}
              >
                <MenuItem id="import">{t('parties.import', 'Import address book')}</MenuItem>
                <MenuItem id="vcard">{t('parties.exportVcard', 'Export as vCard')}</MenuItem>
                <MenuItem id="csv">{t('parties.exportCsv', 'Export as CSV')}</MenuItem>
              </Menu>
            </MenuTrigger>
            <Button variant="primary" icon={<Add fontSize="inherit" />} onPress={() => setCreating(true)}>
              {isPerson ? t('parties.newPerson', 'New person') : t('parties.newOrganization', 'New organisation')}
            </Button>
          </>
        }
      />
      <Tabs
        selectedKey={view}
        onSelectionChange={(key) => key !== view && setParams(key === 'list' ? {} : { view: String(key) })}
      >
        <TabList aria-label={t('parties.views', 'Views')}>
          <Tab id="list">{t('parties.all', 'All')}</Tab>
          <Tab id="review">
            {t('parties.toReview', 'To decide')} {count > 0 ? count : null}
          </Tab>
          <Tab id="dates">{t('parties.upcoming', 'Coming up')}</Tab>
        </TabList>
        <TabPanel id="list" className={styles.panel}>
          <PartyList kind={kind} onOpen={drawer.open} onCreate={() => setCreating(true)} onImport={() => setImporting(true)} />
        </TabPanel>
        <TabPanel id="review" className={styles.panel}>
          {review.failed && !review.data ? (
            <LoadFailed onRetry={review.reload} />
          ) : review.data && catalogue ? (
            <ReviewQueue review={review.data} catalogue={catalogue} />
          ) : (
            <Skeleton lines={6} label={t('shell.loading', 'Loading')} />
          )}
        </TabPanel>
        <TabPanel id="dates" className={styles.panel}>
          {catalogue ? <UpcomingDates kind={kind} catalogue={catalogue} /> : <Skeleton lines={4} label={t('shell.loading', 'Loading')} />}
        </TabPanel>
      </Tabs>
      <CreateDialog isOpen={creating} kind={kind} onClose={() => setCreating(false)} onCreated={drawer.open} />
      <ImportDialog isOpen={importing} onClose={() => setImporting(false)} />
      {catalogue ? <PartyDrawer catalogue={catalogue} /> : null}
    </div>
  );
}

function LoadFailed({ onRetry }: { onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <Notice
      tone="danger"
      title={t('parties.loadFailed', 'Could not load')}
      action={
        <Button size="sm" variant="ghost" onPress={onRetry}>
          {t('document.retry', 'Try again')}
        </Button>
      }
    />
  );
}

function PartyList({
  kind,
  onOpen,
  onCreate,
  onImport,
}: {
  kind: PartyKind;
  onOpen: (id: string) => void;
  onCreate: () => void;
  onImport: () => void;
}) {
  const { t, i18n } = useTranslation();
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
  const isPerson = kind === 'person';
  const inPhotos = useNamedPeople();
  const faces = new Map(inPhotos?.map((g) => [g.person?.id, g.cover_face_id]));

  const columns: BoardColumn<PartySummary>[] = [
    {
      id: 'name',
      label: t('parties.name', 'Name'),
      isRowHeader: true,
      render: (p) => (
        <span className={styles.name}>
          <FaceAvatar name={p.name} faceId={faces.get(p.id)} size="sm" />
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
    ...(isPerson
      ? [
          {
            id: 'life',
            label: t('parties.born', 'Born'),
            width: 180,
            mono: true,
            hideOnNarrow: true,
            render: (p: PartySummary) =>
              p.death_date ? `${p.birth_date ?? '?'} – ${p.death_date}` : (p.birth_date ?? ''),
          },
        ]
      : []),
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
      width: 130,
      mono: true,
      hideOnNarrow: true,
      foldValue: () => null,
      render: (p) => formatRelativeTime(p.updated_at, { locale: i18n.language }),
    },
  ];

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
