import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Navigate, useLocation, useNavigate, useSearchParams } from 'react-router-dom';
import { partyService } from '../../services/api';
import type { PartyKind } from '../../types/generated';
import { Button, IconButton, Menu, MenuItem, MenuTrigger, Skeleton, useToast } from '../../ui';
import { Add, MoreVert } from '../../ui/icons';
import { PageHeader, SectionNav } from '../shell';
import { useCatalogue } from './catalogue';
import { LoadFailed } from './LoadFailed';
import { pathOf, REVIEW_PATH, UPCOMING_PATH, usePartyDrawer } from './party';
import { CreateDialog, ImportDialog } from './PartyDialogs';
import { PartyDrawer } from './PartyDrawer';
import { PartyList } from './PartyList';
import { ReviewQueue } from './ReviewQueue';
import { UpcomingDates } from './UpcomingDates';
import { useReview, waiting } from './useReview';
import styles from './Parties.module.css';

/** Named in the URL, it asks for a new record: `/people?new=1`. */
const NEW_PARAM = 'new';

/** Where the views of the older pages live now. */
const OLD_VIEWS: Record<string, string> = { review: REVIEW_PATH, dates: UPCOMING_PATH };

/** Contacts: people, organisations, what waits for a decision and the days coming up. */
export default function Contacts() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const catalogue = useCatalogue();
  const drawer = usePartyDrawer();
  const review = useReview();
  const [importing, setImporting] = useState(false);
  const listed = (['person', 'organization'] as const).find((kind) => pathOf(kind) === pathname);
  const kind: PartyKind = listed ?? 'person';

  const moved = OLD_VIEWS[params.get('view') ?? ''];
  if (moved) {
    const rest = new URLSearchParams(params);
    rest.delete('view');
    return <Navigate to={{ pathname: moved, search: rest.toString() }} replace />;
  }

  const setCreating = (open: boolean) =>
    setParams(
      (now) => {
        if (open) now.set(NEW_PARAM, '1');
        else now.delete(NEW_PARAM);
        return now;
      },
      { replace: true },
    );
  const loading = <Skeleton lines={6} label={t('shell.loading', 'Loading')} />;

  return (
    <div className={styles.page}>
      <PageHeader
        title={t('shell.nav.contacts', 'Contacts')}
        actions={
          <>
            {listed ? (
              <Button variant="ghost" icon={<Add fontSize="inherit" />} onPress={() => setCreating(true)}>
                {listed === 'person' ? t('parties.newPerson', 'New person') : t('parties.newOrganization', 'New organisation')}
              </Button>
            ) : null}
            <MoreMenu onImport={() => setImporting(true)} />
          </>
        }
      />
      <SectionNav
        label={t('parties.views', 'Views')}
        activeId={pathname}
        items={[
          { id: pathOf('person'), label: t('parties.people', 'People') },
          { id: pathOf('organization'), label: t('parties.organizations', 'Organisations') },
          { id: REVIEW_PATH, label: t('parties.toReview', 'To decide'), count: review.data ? waiting(review.data) : 0 },
          { id: UPCOMING_PATH, label: t('parties.upcoming', 'Coming up') },
        ].map((item) => ({ ...item, to: item.id }))}
      />
      {listed ? (
        <PartyList key={kind} kind={kind} onOpen={drawer.open} onCreate={() => setCreating(true)} onImport={() => setImporting(true)} />
      ) : pathname === REVIEW_PATH ? (
        review.failed && !review.data ? (
          <LoadFailed onRetry={review.reload} />
        ) : review.data && catalogue ? (
          <ReviewQueue review={review.data} catalogue={catalogue} />
        ) : (
          loading
        )
      ) : catalogue ? (
        <UpcomingDates catalogue={catalogue} />
      ) : (
        loading
      )}
      <CreateDialog
        isOpen={params.has(NEW_PARAM)}
        kind={kind}
        onClose={() => setCreating(false)}
        onCreated={(id) => navigate(drawer.href(id), { replace: true })}
      />
      <ImportDialog isOpen={importing} onClose={() => setImporting(false)} />
      {catalogue ? <PartyDrawer catalogue={catalogue} /> : null}
    </div>
  );
}

const EXPORTS = [
  { kind: 'person', format: 'vcard', key: 'parties.exportPeopleVcard', text: 'Export people as vCard' },
  { kind: 'person', format: 'csv', key: 'parties.exportPeopleCsv', text: 'Export people as CSV' },
  { kind: 'organization', format: 'vcard', key: 'parties.exportOrganizationsVcard', text: 'Export organisations as vCard' },
  { kind: 'organization', format: 'csv', key: 'parties.exportOrganizationsCsv', text: 'Export organisations as CSV' },
] as const;

function MoreMenu({ onImport }: { onImport: () => void }) {
  const { t } = useTranslation();
  const toast = useToast();
  const download = async ({ kind, format }: (typeof EXPORTS)[number]) => {
    try {
      const { data } = await partyService.export(kind, format);
      const link = document.createElement('a');
      link.href = URL.createObjectURL(data);
      link.download = `${kind === 'person' ? 'people' : 'organizations'}.${format === 'csv' ? 'csv' : 'vcf'}`;
      link.click();
      URL.revokeObjectURL(link.href);
    } catch {
      toast.show({ title: t('parties.exportFailed', 'Could not export the records'), tone: 'danger' });
    }
  };
  return (
    <MenuTrigger>
      <IconButton label={t('parties.more', 'More actions')} icon={<MoreVert fontSize="small" />} />
      <Menu
        aria-label={t('parties.more', 'More actions')}
        onAction={(key) => {
          const chosen = EXPORTS.find((e) => e.key === key);
          if (chosen) void download(chosen);
          else onImport();
        }}
      >
        <MenuItem id="import">{t('parties.import', 'Import address book')}</MenuItem>
        {EXPORTS.map((e) => (
          <MenuItem key={e.key} id={e.key}>
            {t(e.key, e.text)}
          </MenuItem>
        ))}
      </Menu>
    </MenuTrigger>
  );
}
