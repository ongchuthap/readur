import api from './client'
import type { PurgeResult, RestoreResult, Trash } from '../../types/generated'

export type { Trash, TrashedDocument } from '../../types/generated'

/** Deleted documents, which can be restored for a while (`/trash`). */
export const trashService = {
  /** One page, last deleted first, with how many there are in all. */
  list: (params: { limit: number; offset?: number }) => api.get<Trash>('/trash', { params }),
  /** Brings back what can be; the rest comes back in `failed` with the reason. */
  restore: (ids: string[]) => api.post<RestoreResult>('/trash/restore', { ids }),
  /** Deletes for good, files included. */
  purge: (ids: string[]) => api.post<PurgeResult>('/trash/purge', { ids }),
  empty: () => api.delete<PurgeResult>('/trash'),
}
