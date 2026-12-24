import api from './client'
import type { CreateSavedFilter, SavedFilter, UpdateSavedFilter } from '../../types/generated'

export type { SavedFilter, SavedQuery } from '../../types/generated'

/** Filters kept under a name (`/saved-filters`). */
export const savedFilterService = {
  /** Every saved filter by name, each with how many documents match it now. */
  list: () => api.get<SavedFilter[]>('/saved-filters'),
  create: (data: CreateSavedFilter) => api.post<SavedFilter>('/saved-filters', data),
  update: (id: string, data: UpdateSavedFilter) =>
    api.put<SavedFilter>(`/saved-filters/${id}`, data),
  /** Forgets the filter; the documents it finds are untouched. */
  delete: (id: string) => api.delete(`/saved-filters/${id}`),
}
