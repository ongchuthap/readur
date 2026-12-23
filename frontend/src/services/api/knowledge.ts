import api from './client'
import type {
  AiProviderResponse,
  AiProviderTest,
  AnalysisStatus,
  DocumentKnowledge,
  QueuedAnalysis,
  SaveAiProvider,
  UpdateDocumentProfile,
} from '../../types/generated'

/** Document names, metadata, links and analysis (`/knowledge`). */
export const knowledgeService = {
  get: (documentId: string) => api.get<DocumentKnowledge>(`/knowledge/documents/${documentId}`),
  /** Only the fields present change; null clears one. */
  update: (documentId: string, changes: UpdateDocumentProfile) =>
    api.patch<DocumentKnowledge>(`/knowledge/documents/${documentId}`, changes),
  analyze: (documentId: string) => api.post(`/knowledge/documents/${documentId}/analyze`),
  link: (documentId: string, targetId: string) =>
    api.post<DocumentKnowledge>(`/knowledge/documents/${documentId}/links`, { target_id: targetId }),
  unlink: (linkId: string) => api.delete(`/knowledge/links/${linkId}`),
  status: () => api.get<AnalysisStatus>('/knowledge/status'),
  /** Queues every document never analysed, or whose analysis failed. */
  analyzeAll: () => api.post<QueuedAnalysis>('/knowledge/analyze'),
}

/** AI providers; admins only. API keys go in and never come back out. */
export const aiProviderService = {
  list: () => api.get<AiProviderResponse[]>('/knowledge/providers'),
  create: (data: SaveAiProvider) => api.post<AiProviderResponse>('/knowledge/providers', data),
  update: (id: string, data: SaveAiProvider) =>
    api.put<AiProviderResponse>(`/knowledge/providers/${id}`, data),
  delete: (id: string) => api.delete(`/knowledge/providers/${id}`),
  /** Has the model read a short sample; can take minutes while a local model loads. */
  test: (id: string) => api.post<AiProviderTest>(`/knowledge/providers/${id}/test`),
}
