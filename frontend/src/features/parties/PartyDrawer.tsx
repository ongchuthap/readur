import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { partyService, relationService } from '../../services/api';
import type { PartyFact, PartyRecord } from '../../types/generated';
import {
  Button,
  Dialog,
  IconButton,
  Menu,
  MenuItem,
  MenuTrigger,
  Notice,
  Skeleton,
  SlideOver,
  Tab,
  TabList,
  TabPanel,
  Tabs,
  TextField,
} from '../../ui';
import { MoreVert, Visibility, VisibilityOff } from '../../ui/icons';
import { useLastDefined } from '../../lib/useLastDefined';
import { useDocumentDrawer } from '../document/drawer/DocumentDrawerContext';
import { DocumentThumbnail } from '../document/DocumentThumbnail';
import { ConfirmDialog } from '../intake/shared/parts';
import { RecordLinks } from '../relations/RecordLinks';
import { FaceAvatar, RecordPhotos } from '../photos/RecordPhotos';
import { useFaces } from '../photos/usePhotoData';
import { AccountDialog } from './AccountDialog';
import { Accounts, accountsOf } from './Accounts';
import type { Catalogue } from './catalogue';
import { Overview } from './Overview';
import { formatDay, usePartyDrawer } from './party';
import { PartyDocuments } from './PartyDocuments';
import { PartyPicker } from './PartyPicker';
import { Relations } from './Relations';
import { useServices } from './services';
import { Timeline } from './Timeline';
import { useAct } from './useAct';
import { useLoaded } from './useLoaded';
import styles from './Parties.module.css';

/** The record named by `?party=`, beside the list. */
export function PartyDrawer({ catalogue }: { catalogue: Catalogue }) {
  const { t } = useTranslation();
  const drawer = usePartyDrawer();
  const [reveal, setReveal] = useState(false);
  // Every record opens masked.
  useEffect(() => setReveal(false), [drawer.id]);
  const { data, failed, reload } = useLoaded(drawer.id && `${drawer.id} ${reveal}`, () =>
    partyService.get(drawer.id as string, reveal),
  );
  // Kept while it closes, and while the same record is read again with its secrets.
  const last = useLastDefined(data);
  const record = data ?? (drawer.id === null || last?.id === drawer.id ? last : null);

  // The last overlay to open lies on top. When a reloaded page names a document as well, the
  // document was opened from here, so this waits behind it.
  const covered = useDocumentDrawer().id !== null;
  const [shown, setShown] = useState(false);
  const isOpen = drawer.id !== null && (shown || !covered);
  useEffect(() => setShown(isOpen), [isOpen]);

  return (
    <SlideOver
      title={record?.name ?? t('shell.loading', 'Loading')}
      isOpen={isOpen}
      onOpenChange={(open) => !open && drawer.close()}
      resizable
      storageKey="party"
    >
      {record ? (
        <Profile record={record} catalogue={catalogue} reveal={reveal} onReveal={setReveal} onGone={drawer.close} />
      ) : failed ? (
        <Notice
          tone="danger"
          title={t('parties.loadFailed', 'Could not load')}
          action={
            <Button size="sm" variant="ghost" onPress={reload}>
              {t('document.retry', 'Try again')}
            </Button>
          }
        />
      ) : (
        <Skeleton lines={8} label={t('shell.loading', 'Loading')} />
      )}
    </SlideOver>
  );
}

interface ProfileProps {
  record: PartyRecord;
  catalogue: Catalogue;
  reveal: boolean;
  onReveal: (reveal: boolean) => void;
  /** The record is no longer there. */
  onGone: () => void;
}

function Profile({ record, catalogue, reveal, onReveal, onGone }: ProfileProps) {
  const { t, i18n } = useTranslation();
  const { act, busy } = useAct();
  const [open, setOpen] = useState<'rename' | 'merge' | 'delete' | null>(null);
  const [name, setName] = useState('');
  const close = () => setOpen(null);
  const services = useServices();
  const [tab, setTab] = useState('overview');
  const [account, setAccount] = useState<{ time: number; open: boolean; editing: PartyFact | null; field: string | null }>({
    time: 0,
    open: false,
    editing: null,
    field: null,
  });
  const openAccount = (editing: PartyFact | null, field: string | null) =>
    setAccount((last) => ({ time: last.time + 1, open: true, editing, field }));
  const accountCount = accountsOf(record, catalogue).length;
  const face = useFaces().get(record.id);
  const hasPlace = record.facts.some((f) => f.status === 'accepted' && (f.field.startsWith('address.') || f.place));
  const { life } = record;
  const hasSecrets = record.facts.some((f) => catalogue.find(record.kind, f.field)?.secret);
  const photo = record.facts.find((f) => ['photo', 'logo'].includes(f.field) && f.status === 'accepted')?.document;

  const lived = life.died
    ? `${life.born ?? '?'} – ${life.died}`
    : life.born
      ? t('parties.bornOn', { date: life.born, defaultValue: 'Born {{date}}' })
      : null;
  const about = [
    lived,
    life.age !== null ? t('parties.age', { count: life.age, defaultValue: 'aged {{count}}' }) : null,
    life.memorial_lunar
      ? t('parties.memorialLunar', { day: life.memorial_lunar, defaultValue: 'death anniversary {{day}} (lunar)' })
      : null,
    life.next_memorial
      ? t('parties.nextMemorial', { date: formatDay(life.next_memorial, i18n.language), defaultValue: 'next on {{date}}' })
      : null,
  ].filter(Boolean);

  const rename = async () => {
    if (await act(() => partyService.rename(record.id, name.trim()))) close();
  };

  return (
    <div className={styles.stack}>
      <div className={styles.profile}>
        {photo ? (
          <DocumentThumbnail documentId={photo.id} mimeType="image/jpeg" fallbackIcon={false} />
        ) : (
          <FaceAvatar name={record.name} kind={record.kind} faceId={face} size={face ? 'xl' : 'lg'} />
        )}
        <span className={styles.rowMain}>
          <span className={styles.label}>
            {record.is_self
              ? t('parties.you', 'You')
              : record.kind === 'person'
                ? t('parties.person', 'Person')
                : t('parties.organization', 'Organisation')}
          </span>
          {about.length > 0 ? <span className={styles.value}>{about.join(', ')}</span> : null}
          {hasPlace ? (
            <Link to={`/map?party=${record.id}`} className={styles.link}>
              {t('photos.onMap', 'Show on the map')}
            </Link>
          ) : null}
        </span>
        {hasSecrets ? (
          <IconButton
            label={reveal ? t('parties.hideSecrets', 'Hide secret values') : t('parties.showSecrets', 'Show secret values')}
            icon={reveal ? <VisibilityOff fontSize="small" /> : <Visibility fontSize="small" />}
            onPress={() => onReveal(!reveal)}
          />
        ) : null}
        <MenuTrigger>
          <IconButton label={t('parties.more', 'More actions')} icon={<MoreVert fontSize="small" />} />
          <Menu
            aria-label={t('parties.more', 'More actions')}
            onAction={(key) => {
              if (key === 'me') return void act(() => relationService.setMyself(record.is_self ? null : record.id));
              if (key === 'diagram') return void act(() => relationService.setOffDiagram(record.id, !record.off_diagram));
              if (key === 'rename') setName(record.name);
              setOpen(key as typeof open);
            }}
          >
            <MenuItem id="rename">{t('parties.rename', 'Rename')}</MenuItem>
            <MenuItem id="merge">{t('parties.mergeInto', 'Merge another record into this one')}</MenuItem>
            {record.kind === 'person' ? (
              <MenuItem id="me">{record.is_self ? t('parties.notMe', 'This is not me') : t('parties.me', 'This is me')}</MenuItem>
            ) : null}
            <MenuItem id="diagram">
              {record.off_diagram ? t('parties.onDiagram', 'Put back on the diagrams') : t('parties.offDiagram', 'Leave out of the diagrams')}
            </MenuItem>
            <MenuItem id="delete" danger>
              {t('common.actions.delete')}
            </MenuItem>
          </Menu>
        </MenuTrigger>
      </div>

      {record.merged.length > 0 ? (
        <section aria-label={t('parties.merged', 'Merged into this record')} className={`${styles.section} ${styles.toCheck}`}>
          <h3 className={styles.heading}>{t('parties.merged', 'Merged into this record')}</h3>
          <ul className={styles.list}>
            {record.merged.map((other) => (
              <li key={other.id} className={styles.row}>
                <span className={styles.rowMain}>{other.name}</span>
                <Button size="sm" variant="ghost" isDisabled={busy} onPress={() => void act(() => partyService.separate(other.id))}>
                  {t('parties.separate', 'Separate')}
                </Button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <Tabs selectedKey={tab} onSelectionChange={(key) => setTab(String(key))}>
        <TabList aria-label={t('parties.sections', 'Sections of the record')}>
          <Tab id="overview">{t('parties.overview', 'Overview')}</Tab>
          <Tab id="accounts">
            {t('accounts.title', 'Accounts')} {accountCount > 0 ? accountCount : null}
          </Tab>
          <Tab id="timeline">{t('parties.timeline', 'Timeline')}</Tab>
          <Tab id="relations">{t('parties.relations', 'Relations')}</Tab>
          <Tab id="documents">
            {t('parties.documents', 'Documents')} {record.document_count > 0 ? record.document_count : null}
          </Tab>
        </TabList>
        <TabPanel id="overview" className={styles.panel}>
          <RecordPhotos partyId={record.id} />
          <Overview
            record={record}
            catalogue={catalogue}
            services={services}
            onShowAccounts={() => setTab('accounts')}
            onAddAccount={(field) => openAccount(null, field)}
          />
        </TabPanel>
        <TabPanel id="accounts" className={styles.panel}>
          {services ? (
            <Accounts
              record={record}
              catalogue={catalogue}
              services={services}
              reveal={reveal}
              onAdd={() => openAccount(null, null)}
              onEdit={(editing) => openAccount(editing, null)}
            />
          ) : (
            <Skeleton lines={6} label={t('shell.loading', 'Loading')} />
          )}
        </TabPanel>
        <TabPanel id="timeline" className={styles.panel}>
          <Timeline record={record} catalogue={catalogue} />
        </TabPanel>
        <TabPanel id="relations" className={styles.panel}>
          <Relations record={record} catalogue={catalogue} />
          <RecordLinks record={record} catalogue={catalogue} />
        </TabPanel>
        <TabPanel id="documents" className={styles.panel}>
          <PartyDocuments partyId={record.id} catalogue={catalogue} />
        </TabPanel>
      </Tabs>

      {services ? (
        <AccountDialog
          key={account.time}
          isOpen={account.open}
          onClose={() => setAccount((a) => ({ ...a, open: false }))}
          record={record}
          services={services}
          editing={account.editing}
          field={account.field}
        />
      ) : null}
      <Dialog
        isOpen={open === 'rename'}
        onOpenChange={close}
        size="sm"
        title={t('parties.rename', 'Rename')}
        actions={
          <>
            <Button variant="ghost" onPress={close}>
              {t('common.actions.cancel')}
            </Button>
            <Button variant="primary" isPending={busy} isDisabled={!name.trim()} onPress={() => void rename()}>
              {t('common.actions.save')}
            </Button>
          </>
        }
      >
        <TextField
          label={t('parties.name', 'Name')}
          description={t('parties.renameHint', 'Documents that print the old name are still recognised.')}
          value={name}
          onChange={setName}
          maxLength={300}
          autoFocus
        />
      </Dialog>
      <Dialog isOpen={open === 'merge'} onOpenChange={close} title={t('parties.mergeInto', 'Merge another record into this one')}>
        <div className={styles.section}>
          <p className={styles.hint}>
            {t('parties.mergeHint', 'Facts and documents of both are shown together. You can separate them again later.')}
          </p>
          <PartyPicker
            label={t('parties.find', 'Find a record')}
            kind={record.kind}
            exclude={[record.id]}
            onPick={(other) => {
              close();
              void act(() => partyService.merge(record.id, other.id));
            }}
          />
        </div>
      </Dialog>
      <ConfirmDialog
        isOpen={open === 'delete'}
        onOpenChange={close}
        title={t('parties.deleteFact', { name: record.name, defaultValue: 'Delete “{{name}}”?' })}
        confirmLabel={t('common.actions.delete')}
        isPending={busy}
        onConfirm={async () => {
          const deleted = await act(() => partyService.delete(record.id));
          close();
          if (deleted) onGone();
        }}
      >
        <p className={styles.hint}>
          {t('parties.deleteHint', 'Everything recorded here is lost. The documents are kept.')}
        </p>
      </ConfirmDialog>
    </div>
  );
}
