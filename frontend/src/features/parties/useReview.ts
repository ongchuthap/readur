import { partyService } from '../../services/api';
import type { PartyReview } from '../../types/generated';
import { useLoaded, type Loaded } from './useLoaded';

/** What waits for a decision about people and about organisations, as one list. */
export function joinReviews(a: PartyReview, b: PartyReview): PartyReview {
  return {
    mentions: [...a.mentions, ...b.mentions].sort((x, y) => y.document_count - x.document_count),
    mention_total: a.mention_total + b.mention_total,
    proposals: [...a.proposals, ...b.proposals],
    proposal_total: a.proposal_total + b.proposal_total,
    duplicates: [...a.duplicates, ...b.duplicates],
  };
}

/** How many decisions wait. */
export const waiting = (review: PartyReview) => review.mention_total + review.proposal_total + review.duplicates.length;

export const useReview = (): Loaded<PartyReview> =>
  useLoaded('review', async () => {
    const [people, organizations] = await Promise.all([partyService.review('person'), partyService.review('organization')]);
    return { data: joinReviews(people.data, organizations.data) };
  });
