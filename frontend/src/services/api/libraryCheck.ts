import api from './client'
import type { FindingKind, LibraryCheck, LibraryFindings, RemovedLeftOver } from '../../types/generated'

export type { FindingKind, LibraryCheck, LibraryFinding, LibraryFindings } from '../../types/generated'

/** Whether every stored file is there and undamaged (`/library`). */
export const libraryCheckService = {
  /** The last check, or the one running, and how much is wrong now. */
  status: () => api.get<LibraryCheck>('/library/check'),
  start: (readEverything: boolean) => api.post('/library/check', { read_everything: readEverything }),
  stop: () => api.delete('/library/check'),
  findings: (params: { kind?: FindingKind; limit: number; offset?: number }) =>
    api.get<LibraryFindings>('/library/findings', { params }),
  /** Puts the same file back in place of a missing or damaged one. */
  replace: (findingId: string, file: File) => {
    const form = new FormData()
    form.append('file', file)
    return api.post(`/library/findings/${findingId}/file`, form, {
      headers: { 'Content-Type': 'multipart/form-data' },
    })
  },
  /** Takes a changed file as it is. */
  accept: (findingId: string) => api.post(`/library/findings/${findingId}/accept`),
  removeLeftOver: (ids: string[]) => api.post<RemovedLeftOver>('/library/left-over/remove', { ids }),
}
