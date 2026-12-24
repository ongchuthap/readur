import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { relationService } from '../../services/api';
import { EmptyState, Segmented, Select, SelectItem, Skeleton } from '../../ui';
import { useIsNarrow } from '../../ui/shared/useMediaQuery';
import { Share } from '../../ui/icons';
import { useLastDefined } from '../../lib/useLastDefined';
import { PageHeader } from '../shell';
import { useCatalogue, type Catalogue } from '../parties/catalogue';
import { ContactsNav } from '../parties/ContactsNav';
import { PartyDrawer } from '../parties/PartyDrawer';
import { useLoaded } from '../parties/useLoaded';
import { useReview } from '../parties/useReview';
import { useAddress, type Address, type UseAddress, type View } from './address';
import { AroundView } from './AroundView';
import { BetweenView } from './BetweenView';
import { FamilyView } from './FamilyView';
import { OverviewView } from './OverviewView';
import { PaperView } from './PaperView';
import { useParty, Who } from './Who';
import styles from './Relations.module.css';

/** Who has to do with whom: everybody, around one, a family, or between two. */
export default function RelationsPage() {
  const { t } = useTranslation();
  const catalogue = useCatalogue();
  const address = useAddress();
  const review = useReview();
  const { view, who, to, paper } = address.address;
  const first = useParty(who);
  const second = useParty(view === 'between' ? to : null);
  const me = useLoaded('self', () => relationService.myself()).data?.party;
  // The name stays on the button while the next one loads.
  const name = useLastDefined(first.data)?.name;
  const isOrganization = first.data?.kind === 'organization';

  const isNarrow = useIsNarrow();
  const views: { id: View; label: string }[] = [
    { id: 'overview', label: t('relations.views.overview', 'Everybody') },
    { id: 'around', label: t('relations.views.around', 'Around one') },
    { id: 'family', label: t('relations.views.family', 'Family') },
    { id: 'between', label: t('relations.views.between', 'Between two') },
  ];
  const offered = views.filter((v) => v.id !== 'family' || !isOrganization || view === 'family');
  const show = (next: View) => address.go(leading(next, address.address, me?.id ?? null));

  return (
    <div className={styles.page}>
      <PageHeader title={t('shell.nav.contacts', 'Contacts')} />
      <ContactsNav review={review.data} />
      <div className={styles.whos}>
        {isNarrow ? (
          <Select aria-label={t('relations.view', 'Show')} className={styles.viewSelect} selectedKey={view} onSelectionChange={(key) => show(key as View)}>
            {offered.map((v) => (
              <SelectItem key={v.id} id={v.id}>
                {v.label}
              </SelectItem>
            ))}
          </Select>
        ) : (
          <Segmented label={t('relations.view', 'Show')} value={view} onChange={show} items={offered} />
        )}
        {view === 'overview' || (view === 'around' && paper) ? null : (
          <>
            <Who
              label={view === 'between' ? t('relations.from', 'From') : t('relations.whose', 'In the middle')}
              name={who ? name : null}
              kind={view === 'family' ? 'person' : undefined}
              exclude={to ? [to] : undefined}
              onPick={(id) => address.go({ who: id })}
            />
            {view === 'between' ? (
              <>
                <span className={styles.hint}>{t('relations.andWord', 'and')}</span>
                <Who label={t('relations.to', 'To')} name={to ? second.data?.name : null} exclude={who ? [who] : undefined} onPick={(id) => address.go({ to: id })} />
              </>
            ) : null}
          </>
        )}
      </div>
      {catalogue ? <Body address={address} catalogue={catalogue} /> : <Skeleton lines={8} label={t('shell.loading', 'Loading')} />}
      {catalogue ? <PartyDrawer catalogue={catalogue} /> : null}
    </div>
  );
}

/** What another view starts with: the same person or the user, unless it is about everybody. */
const leading = (view: View, now: Address, me: string | null): Partial<Address> => ({
  view,
  who: view === 'overview' ? null : (now.who ?? now.pick ?? me),
  to: view === 'between' ? now.to : null,
  paper: null,
  within: null,
  all: false,
});

function Body({ address, catalogue }: { address: UseAddress; catalogue: Catalogue }): ReactNode {
  const { t } = useTranslation();
  const { view, who, to, paper } = address.address;
  if (view === 'overview') return <OverviewView catalogue={catalogue} address={address} />;
  if (view === 'around' && paper) return <PaperView id={paper} catalogue={catalogue} address={address} />;
  if (view === 'around' && who) return <AroundView id={who} catalogue={catalogue} address={address} />;
  if (view === 'family' && who) return <FamilyView id={who} catalogue={catalogue} address={address} />;
  if (view === 'between' && who && to) return <BetweenView from={who} to={to} catalogue={catalogue} address={address} />;
  return (
    <EmptyState
      icon={<Share fontSize="inherit" />}
      title={view === 'between' ? t('relations.chooseTwo', 'Choose two to see how they are linked') : t('relations.chooseOne', 'Choose whom to look around')}
    />
  );
}
