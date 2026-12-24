import { useTranslation } from 'react-i18next';
import { partyService } from '../../services/api';
import type { UpcomingDate } from '../../types/generated';
import type { Catalogue } from './catalogue';

/** The coming days of people and organisations together, soonest first. */
export async function upcomingDates(days: number): Promise<UpcomingDate[]> {
  const [people, organizations] = await Promise.all([partyService.dates('person', days), partyService.dates('organization', days)]);
  return [...people.data, ...organizations.data].sort((a, b) => a.date.localeCompare(b.date));
}

/** What happens on a coming day: "Birthday, turns 42", "Death anniversary, 14/12 in the lunar calendar". */
export function useDateText(catalogue: Catalogue | null): (date: UpcomingDate) => string {
  const { t } = useTranslation();
  return (d) => {
    const field = catalogue?.fieldName(d.party.kind, d.field) ?? '';
    const years = d.years ? t('parties.dates.years', { count: d.years, defaultValue: '{{count}} years' }) : null;
    const said = {
      birthday: () => [
        d.years
          ? t('parties.dates.birthday', { years: d.years, defaultValue: 'Birthday, turns {{years}}' })
          : t('parties.dates.birthdayPlain', 'Birthday'),
      ],
      memorial: () => [
        t('parties.dates.memorial', 'Death anniversary'),
        d.lunar ? t('parties.dates.lunar', { day: d.lunar, defaultValue: '{{day}} in the lunar calendar' }) : null,
        years,
      ],
      expiry: () => [t('parties.dates.expiry', { what: field, defaultValue: '{{what}} expires' })],
      anniversary: () => [field, years],
    }[d.kind]();
    return said.filter(Boolean).join(', ');
  };
}
