import type { TFunction } from 'i18next';
import { failureKind, humanizeFailureReason } from '../../lib/failureReason';
import type { PartyKind, PartyReview } from '../../types/generated';
import { formatRelativeTime } from '../../lib/relativeTime';
import { REVIEW_PATH } from '../parties/party';
import { isProblem, laneHealth, laneHref, type SourceArrivals } from './arrivals';
import type { FailedOcrPage } from './data';
import { formatCount } from './format';
import type { FailedOcrDocument } from './types';

export type DecisionKind = PartyKind | 'document' | 'source';

/** Something only the user can settle, and where to do it. */
export interface Decision {
  id: string;
  kind: DecisionKind;
  title: string;
  detail: string;
  to: string;
}

export interface Waiting {
  reviews: Partial<Record<PartyKind, PartyReview>>;
  failed: FailedOcrPage | undefined;
  lanes: SourceArrivals[] | undefined;
}

/** How many distinct causes a row names. */
const CAUSES = 2;

/** The most frequent causes among the recent failures, in plain words. */
export function topCauses(docs: FailedOcrDocument[]): string[] {
  const counts = new Map<string, { n: number; summary: string }>();
  for (const d of docs) {
    const raw = d.error_message ?? '';
    const kind = failureKind(raw, d.failure_reason);
    const summary = humanizeFailureReason(raw, d.failure_reason).summary;
    const key = kind === 'other' ? `other:${summary}` : kind;
    const entry = counts.get(key) ?? { n: 0, summary };
    entry.n += 1;
    counts.set(key, entry);
  }
  return [...counts.values()]
    .sort((a, b) => b.n - a.n)
    .slice(0, CAUSES)
    .map((c) => c.summary);
}

function sourcesToCheck(lanes: SourceArrivals[], t: TFunction, locale: string): Decision[] {
  return lanes.filter((lane) => isProblem(lane)).map((lane) => {
    const { name } = lane;
    const says = {
      error: () => ({
        title: t('home.decide.source', '{{name}} cannot be read', { name }),
        detail: t('home.decide.sourceDetail', 'Nothing new comes in from there until this is fixed'),
      }),
      warning: () => ({
        title: t('home.decide.sourceWarning', '{{name}} needs a look', { name }),
        detail: t('home.decide.sourceWarningDetail', 'The last check of this source found a problem'),
      }),
      quiet: () => ({
        title: t('home.decide.sourceQuiet', '{{name}} has gone quiet', { name }),
        detail: t('home.decide.sourceQuietDetail', 'The last document came {{when}}', {
          when: formatRelativeTime(lane.last_arrival_at, { locale }),
        }),
      }),
    }[laneHealth(lane) as 'error' | 'warning' | 'quiet']();
    return { id: `source ${lane.key}`, kind: 'source', to: laneHref(lane), ...says };
  });
}

function unreadable(failed: FailedOcrPage, t: TFunction, locale: string): Decision[] {
  if (failed.total === 0) return [];
  return [
    {
      id: 'failed',
      kind: 'document',
      title: t('home.decide.failed', '{{formatted}} documents could not be read', {
        count: failed.total,
        formatted: formatCount(failed.total, locale),
      }),
      detail: topCauses(failed.documents).join(', '),
      to: '/intake?section=attention',
    },
  ];
}

function records(kind: PartyKind, review: PartyReview, t: TFunction, locale: string): Decision[] {
  const pairs = review.duplicates.map<Decision>((pair) => ({
    id: `pair ${pair.first.id} ${pair.second.id}`,
    kind,
    title:
      pair.first.name === pair.second.name
        ? t('home.decide.sameName', 'Are the two records of {{name}} one?', { name: pair.first.name })
        : t('home.decide.same', 'Are {{first}} and {{second}} the same?', { first: pair.first.name, second: pair.second.name }),
    detail: t('home.decide.sameDetail', 'Both have {{reason}}', { reason: pair.reason }),
    to: REVIEW_PATH,
  }));
  const names = review.mentions.map<Decision>((mention) => {
    const where = t('home.decide.inDocuments', 'In {{formatted}} documents', {
      count: mention.document_count,
      formatted: formatCount(mention.document_count, locale),
    });
    const likely = mention.candidates[0];
    return {
      id: `name ${kind} ${mention.name}`,
      kind,
      title:
        kind === 'person'
          ? t('home.decide.who', 'Who is “{{name}}”?', { name: mention.name })
          : t('home.decide.which', 'What is “{{name}}”?', { name: mention.name }),
      detail: likely ? `${where}, ${t('home.decide.maybe', 'perhaps {{name}}', { name: likely.name })}` : where,
      to: REVIEW_PATH,
    };
  });
  const facts: Decision[] =
    review.proposal_total === 0
      ? []
      : [
          {
            id: `facts ${kind}`,
            kind,
            title: t('home.decide.facts', '{{formatted}} facts to check', {
              count: review.proposal_total,
              formatted: formatCount(review.proposal_total, locale),
            }),
            detail:
              kind === 'person'
                ? t('home.decide.aboutPeople', 'About people, read from documents')
                : t('home.decide.aboutOrganizations', 'About organisations, read from documents'),
            to: REVIEW_PATH,
          },
        ];
  return [...pairs, ...facts, ...names];
}

/** How many wait in all; the rows only name the first of them. */
function countOf(review: PartyReview | undefined): number {
  return review ? review.mention_total + review.duplicates.length + (review.proposal_total > 0 ? 1 : 0) : 0;
}

/** What is broken first, then what stays undecided; people and organisations take turns. */
export function decisions(waiting: Waiting, t: TFunction, locale: string): { rows: Decision[]; total: number } {
  const { reviews, failed, lanes } = waiting;
  const urgent = [
    ...(lanes ? sourcesToCheck(lanes, t, locale) : []),
    ...(failed ? unreadable(failed, t, locale) : []),
  ];
  const people = reviews.person ? records('person', reviews.person, t, locale) : [];
  const organizations = reviews.organization ? records('organization', reviews.organization, t, locale) : [];
  const turns = Array.from({ length: Math.max(people.length, organizations.length) }, (_, i) => [
    people[i],
    organizations[i],
  ]).flat();
  return {
    rows: [...urgent, ...turns.filter((d) => d !== undefined)],
    total: urgent.length + countOf(reviews.person) + countOf(reviews.organization),
  };
}
