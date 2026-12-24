import api from './client'
import type { LabelLearning, LabelMode, LabelSuggestions } from '../../types/generated'

export type { LabelLearning, LabelMode, LabelSuggestion, LearnedLabel } from '../../types/generated'

/** The model that learns which labels the user gives (`/labels/learning`). */
export const labelLearningService = {
  status: () => api.get<LabelLearning>('/labels/learning'),
  setMode: (mode: LabelMode) => api.put<LabelLearning>('/labels/learning', { mode }),
  /** Learns again in the background; `status` tells when it is done. */
  learn: () => api.post<LabelLearning>('/labels/learning/train'),
  /** Labels the user has not decided on for one document. */
  suggestions: (documentId: string) =>
    api.get<LabelSuggestions>(`/labels/documents/${documentId}/suggestions`),
  /** The label is never suggested for this document again. */
  refuse: (documentId: string, labelId: string) =>
    api.delete(`/labels/documents/${documentId}/suggestions/${labelId}`),
}
