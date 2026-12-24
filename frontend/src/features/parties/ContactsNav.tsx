import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import type { PartyReview } from '../../types/generated';
import { SectionNav } from '../shell';
import { pathOf, REVIEW_PATH, UPCOMING_PATH } from './party';
import { waiting } from './useReview';

/** The pages about people and organisations. */
export function ContactsNav({ review }: { review: PartyReview | null }) {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  return (
    <SectionNav
      label={t('parties.views', 'Views')}
      activeId={pathname}
      items={[
        { id: pathOf('person'), label: t('parties.people', 'People') },
        { id: pathOf('organization'), label: t('parties.organizations', 'Organisations') },
        { id: '/relations', label: t('shell.nav.relations', 'Relations') },
        { id: REVIEW_PATH, label: t('parties.toReview', 'To decide'), count: review ? waiting(review) : 0 },
        { id: UPCOMING_PATH, label: t('parties.upcoming', 'Coming up') },
      ].map((item) => ({ ...item, to: item.id }))}
    />
  );
}
