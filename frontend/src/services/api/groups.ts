import api from './client'
import type { CreateGroup, DocumentGroup, UpdateGroup } from '../../types/generated'

export type { DocumentGroup } from '../../types/generated'

/** Nested groups of shortcuts to documents (`/groups`). */
export const groupService = {
  /** Every group of the user as a flat list; `parent_id` makes the tree. */
  list: () => api.get<DocumentGroup[]>('/groups'),
  create: (data: CreateGroup) => api.post<DocumentGroup>('/groups', data),
  /** `parent_id: null` moves the group to the top level; leaving it out keeps its place. */
  update: (id: string, data: UpdateGroup) => api.put<DocumentGroup>(`/groups/${id}`, data),
  /** Deletes the group and those nested in it; the documents are kept. */
  delete: (id: string) => api.delete(`/groups/${id}`),
  addDocuments: (id: string, documentIds: string[]) =>
    api.post(`/groups/${id}/documents`, { document_ids: documentIds }),
  removeDocument: (id: string, documentId: string) =>
    api.delete(`/groups/${id}/documents/${documentId}`),
}
