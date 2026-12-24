import api from './client'
import type { NearDuplicates, PairDecision, SimilarDocuments } from '../../types/generated'

export type {
  DocumentBrief,
  NearDuplicate,
  NearDuplicates,
  PairDecision,
  SimilarDocument,
  SimilarDocuments,
} from '../../types/generated'

/** Documents like another, and papers that may be stored twice. */
export const likenessService = {
  similar: (documentId: string) => api.get<SimilarDocuments>(`/documents/${documentId}/similar`),
  /** Pairs nobody decided on, the likeliest first. */
  pairs: (limit = 25, offset = 0) =>
    api.get<NearDuplicates>('/documents/duplicates/near', { params: { limit, offset } }),
  /** Remembers whether two documents are one paper. Deletes nothing. */
  decide: (first_id: string, second_id: string, decision: PairDecision) =>
    api.put('/documents/duplicates/near', { first_id, second_id, decision }),
}
