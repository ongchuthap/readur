import { useDrawerParam } from '../../lib/useDrawerParam';
import type { PartyFact, PartyKind } from '../../types/generated';

/** The URL param naming the record open in the drawer. */
export const PARTY_PARAM = 'party';

/** Where decisions wait, and the days coming up. */
export const REVIEW_PATH = '/contacts/review';
export const UPCOMING_PATH = '/contacts/upcoming';

export const pathOf = (kind: PartyKind) => (kind === 'person' ? '/people' : '/organizations');

/** A link that opens a record on the page of its kind. */
export const partyHref = (party: { id: string; kind: PartyKind }) => `${pathOf(party.kind)}?${PARTY_PARAM}=${party.id}`;

export const usePartyDrawer = () => useDrawerParam(PARTY_PARAM);

/** What a link needs to open a record over the page it is on. */
export function usePartyLink() {
  const { href, linkState } = usePartyDrawer();
  return (id: string) => ({ to: href(id), state: linkState });
}

/** "1/2/2020 – 5/6/2021", "1/2/2020 –", "– 5/6/2021", or null. */
export function period(fact: { start?: string | null; end?: string | null }): string | null {
  const { start, end } = fact;
  if (!start && !end) return null;
  if (!end) return start ?? null;
  return `${start ?? ''} – ${end}`.trim();
}

const YEAR = /\d{4}/;

/** The year in a date as recorded ("1/2/2019", "2019", "about 2019"), if it has one. */
export const yearOf = (date?: string | null): string | null => (date ? (YEAR.exec(date)?.[0] ?? null) : null);

/** What a relation says besides who: the capacity. One read from a document may hold just the name. */
export const capacity = (value: string, other: { name: string }): string =>
  value.toLowerCase() === other.name.toLowerCase() ? '' : value;

/** The first thing a fact says; the rest goes on the line under it. */
export function headline(fact: PartyFact): string {
  const said = fact.related?.name ?? fact.value;
  return said || period(fact) || fact.place || fact.number || fact.note || fact.document?.name || '';
}

/** The age someone born on `birth` had when `fact` happened; not exact when only a year or month is known. */
export function ageAt(birth: PartyFact | undefined, fact: PartyFact): { years: number; exact: boolean } | null {
  const born = birth?.start_min;
  const day = fact.start_min ?? fact.end_min;
  if (!birth || !born || !day || born.slice(0, 4) !== birth.start_max?.slice(0, 4)) return null;
  const years = Number(day.slice(0, 4)) - Number(born.slice(0, 4));
  const exact = born === birth.start_max && day === (fact.start_min ? fact.start_max : fact.end_max);
  return { years: exact && day.slice(5) < born.slice(5) ? years - 1 : years, exact };
}

/** A date from the server ("2026-02-03") in the user's locale. */
export const formatDay = (day: string, locale: string): string =>
  new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' }).format(
    new Date(`${day}T00:00:00Z`),
  );
