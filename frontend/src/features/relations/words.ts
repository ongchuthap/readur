import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { LinkKind, Neighbour, NetworkLink, NetworkRelation, Shared } from '../../types/generated';
import type { Catalogue } from '../parties/catalogue';
import { capacity, formatDay, yearOf } from '../parties/party';

/** How thick a line is: one paper, a few, many. */
export function weightOf({ papers, photo_sessions }: Shared): 1 | 2 | 3 {
  const met = papers + photo_sessions;
  return met >= 5 ? 3 : met >= 2 ? 2 : 1;
}

export interface Words {
  /** From when to when, or null: "2015–2019", "to 2019". */
  when: (period: { start?: string | null; end?: string | null; ended?: boolean }) => string | null;
  /** A date from the server, written out. */
  day: (date: string) => string;
  /** What the other one is, its position, and until when: "Kế toán trưởng, đến 2019". */
  relation: (relation: NetworkRelation, other: { name: string }) => string;
  /** The papers and photos of both, or null: "3 documents". */
  shared: (shared: Shared) => string | null;
  /** The first thing to say about a link, short enough for a card. */
  short: (link: Pick<NetworkLink, 'relations' | 'shared'>, other: { name: string }) => string;
  /** All of it. */
  full: (link: Pick<NetworkLink, 'relations' | 'shared'>, other: { name: string }) => string;
  /** A card for whoever does not see the picture. */
  card: (node: Pick<Neighbour, 'party' | 'relations' | 'shared'>, alsoWith: readonly string[]) => string;
  list: (items: readonly string[]) => string;
}

/** What links people and organisations, in words. */
export function useWords(catalogue: Catalogue): Words {
  const { t, i18n } = useTranslation();
  return useMemo(() => {
    const list = (items: readonly string[]) => new Intl.ListFormat(i18n.language, { type: 'conjunction' }).format(items);
    const when: Words['when'] = ({ start, end, ended }) => {
      const [from, to] = [yearOf(start), yearOf(end)];
      if (from && to) return from === to ? to : `${from}–${to}`;
      if (to) return t('relations.until', { year: to, defaultValue: 'to {{year}}' });
      if (ended) return t('relations.ended', 'ended');
      return from ? t('relations.since', { year: from, defaultValue: 'from {{year}}' }) : null;
    };
    const what = (r: NetworkRelation, other: { name: string }, period: string | null) =>
      [(r.note && capacity(r.note, other)) || catalogue.say(r.label), period, r.kind === 'proposed' ? t('relations.suggested', 'suggested') : null]
        .filter(Boolean)
        .join(', ');
    const relation: Words['relation'] = (r, other) => what(r, other, when(r));
    const shared: Words['shared'] = ({ papers, photo_sessions }) => {
      const parts = [
        papers > 0 ? t('relations.documents', { count: papers, defaultValue: '{{count}} documents', defaultValue_one: '1 document' }) : null,
        photo_sessions > 0
          ? t('relations.photos', { count: photo_sessions, defaultValue: 'in photos {{count}} times', defaultValue_one: 'in photos once' })
          : null,
      ].filter((part) => part !== null);
      return parts.length ? parts.join(', ') : null;
    };
    const short: Words['short'] = ({ relations: [first], shared: common }, other) =>
      // Since when is left to the panel: what counts on a card is whether it still holds.
      first ? what(first, other, first.ended ? when({ ...first, start: null }) : null) : (shared(common) ?? '');
    const full: Words['full'] = (link, other) =>
      [...link.relations.map((r) => relation(r, other)), shared(link.shared)].filter(Boolean).join(', ');
    const card: Words['card'] = (node, alsoWith) =>
      [
        node.party.name,
        node.party.kind === 'person' ? t('parties.person', 'Person') : t('parties.organization', 'Organisation'),
        node.party.tentative ? t('relations.unconfirmed', 'not confirmed yet') : null,
        full(node, node.party),
        alsoWith.length ? t('relations.alsoWith', { names: list(alsoWith), defaultValue: 'also linked with {{names}}' }) : null,
      ]
        .filter(Boolean)
        .join(', ');
    const day = (date: string) => formatDay(date, i18n.language);
    return { when, day, relation, shared, short, full, card, list };
  }, [t, i18n.language, catalogue]);
}
