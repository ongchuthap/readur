import api from './client'
import type {
  CreateParty,
  DocumentParties,
  FactInput,
  ImportOutcome,
  PartyCatalogue,
  PartyDocumentPage,
  PartyKind,
  PartyPage,
  PartyRecord,
  PartyReview,
  SettleMention,
  UpcomingDate,
} from '../../types/generated'

/** The members of a fact to change; null empties one. */
export type FactChanges = { [K in keyof FactInput]?: FactInput[K] | null }

/** People and organisations (`/parties`). */
export const partyService = {
  catalogue: () => api.get<PartyCatalogue>('/parties/catalogue'),
  list: (params: { kind?: PartyKind; query?: string; order?: 'name' | 'recent'; limit?: number; offset?: number }) =>
    api.get<PartyPage>('/parties', { params }),
  /** Secret values come masked unless `reveal`. */
  get: (id: string, reveal = false) => api.get<PartyRecord>(`/parties/${id}`, { params: { reveal } }),
  create: (data: CreateParty) => api.post<PartyRecord>('/parties', data),
  /** The old name is kept as another name. */
  rename: (id: string, name: string) => api.patch<PartyRecord>(`/parties/${id}`, { name }),
  /** Deletes the record and its facts; documents are kept. */
  delete: (id: string) => api.delete(`/parties/${id}`),
  documents: (id: string, offset = 0) =>
    api.get<PartyDocumentPage>(`/parties/${id}/documents`, { params: { offset } }),

  addFact: (id: string, fact: FactInput) => api.post<PartyRecord>(`/parties/${id}/facts`, fact),
  updateFact: (factId: string, changes: FactChanges) =>
    api.patch<PartyRecord>(`/parties/facts/${factId}`, changes),
  deleteFact: (factId: string) => api.delete(`/parties/facts/${factId}`),
  /** Records proposed facts, or rejects them for good. */
  decide: (factIds: string[], accept: boolean) =>
    api.post<number>('/parties/facts/decide', { fact_ids: factIds, accept }),

  ofDocument: (documentId: string) => api.get<DocumentParties>(`/parties/documents/${documentId}`),
  link: (documentId: string, id: string, roles?: string[]) =>
    api.put<DocumentParties>(`/parties/documents/${documentId}/${id}`, { roles }),
  unlink: (documentId: string, id: string) => api.delete(`/parties/documents/${documentId}/${id}`),

  review: (kind: PartyKind) => api.get<PartyReview>('/parties/review', { params: { kind } }),
  settle: (decision: SettleMention) => api.post<PartyRecord | null>('/parties/mentions', decision),
  /** `id` stays and takes in `other`. */
  merge: (id: string, other: string) => api.post<PartyRecord>(`/parties/${id}/merge`, { party_id: other }),
  separate: (id: string) => api.post<PartyRecord>(`/parties/${id}/separate`),
  markDistinct: (id: string, other: string) => api.post(`/parties/${id}/distinct`, { party_id: other }),

  dates: (kind: PartyKind, days: number) =>
    api.get<UpcomingDate[]>('/parties/dates', { params: { kind, days } }),
  /** The address book without secret fields. */
  export: (kind: PartyKind, format: 'vcard' | 'csv') =>
    api.get<Blob>('/parties/export', { params: { kind, format }, responseType: 'blob' }),
  import: (text: string) =>
    api.post<ImportOutcome>('/parties/import', text, { headers: { 'Content-Type': 'text/plain' } }),
}
