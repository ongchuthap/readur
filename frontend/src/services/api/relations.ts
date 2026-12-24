import api from './client'
import type {
  Around,
  Clusters,
  Connection,
  DocumentAround,
  Evidence,
  FamilyTree,
  LinkGroup,
  LinkingState,
  Mentions,
  NamesInText,
  ResolvedName,
  SelfParty,
} from '../../types/generated'

export interface AroundParams {
  limit?: number
  types?: readonly LinkGroup[]
  /** Only what held in this year. */
  at?: number
  suggested?: boolean
  /** Also those in just one document with it. */
  once?: boolean
  /** Show secret relations. */
  reveal?: boolean
}

/** Who has to do with whom (`/parties/…`). */
export const relationService = {
  around: (id: string, { types, ...params }: AroundParams = {}) =>
    api.get<Around>(`/parties/${id}/around`, { params: { ...params, types: types?.join(',') } }),
  aroundDocument: (documentId: string) => api.get<DocumentAround>(`/parties/documents/${documentId}/around`),
  family: (id: string, params: { up?: number; down?: number; suggested?: boolean } = {}) =>
    api.get<FamilyTree>(`/parties/${id}/family`, { params }),
  /** `include` names records to look through although they are left out: ids, `myself`, `everywhere`. */
  connection: (from: string, to: string, params: { include?: string; suggested?: boolean; reveal?: boolean } = {}) =>
    api.get<Connection>('/parties/connection', { params: { from, to, ...params } }),
  evidence: (a: string, b: string, params: { limit?: number; offset?: number; reveal?: boolean } = {}) =>
    api.get<Evidence>('/parties/evidence', { params: { a, b, ...params } }),
  /** The whole archive in groups, or the records of the group that `within` is in. */
  clusters: (params: { within?: string; include?: string; suggested?: boolean } = {}) =>
    api.get<Clusters>('/parties/clusters', { params }),

  /** The names in a document's text, and whom each means. */
  namesIn: (documentId: string) => api.get<NamesInText>(`/parties/documents/${documentId}/names`),
  /** What names written as `[[Name]]` stand for, in the same order. */
  resolve: (names: readonly string[]) => api.post<ResolvedName[]>('/parties/resolve', { names }),
  /** Where a record is named: notes, comments and documents. */
  mentions: (id: string, params: { limit?: number; offset?: number } = {}) => api.get<Mentions>(`/parties/${id}/mentions`, { params }),

  /** Which record is the user's own. */
  myself: () => api.get<SelfParty>('/parties/self'),
  setMyself: (id: string | null) => api.put<SelfParty>('/parties/self', { party_id: id }),
  setOffDiagram: (id: string, offDiagram: boolean) => api.put(`/parties/${id}/diagram`, { off_diagram: offDiagram }),
  /** Whether names are read and linked, and how many documents still wait. */
  linking: () => api.get<LinkingState>('/parties/linking'),
  setLinking: (enabled: boolean) => api.put<LinkingState>('/parties/linking', { enabled }),
}
