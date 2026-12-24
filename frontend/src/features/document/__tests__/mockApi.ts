import { vi } from 'vitest';

/**
 * Shape of the services barrel as the document feature uses it. Test files pass this factory
 * to `vi.mock('../../../services/api', …)` and set return values in `beforeEach` (the global
 * setup resets every mock before each test).
 */
export function createApiMock() {
  const api = { get: vi.fn(), put: vi.fn(), post: vi.fn(), delete: vi.fn() };
  return {
    default: api,
    api,
    documentService: {
      getById: vi.fn(),
      getOcrText: vi.fn(),
      view: vi.fn(),
      download: vi.fn(),
      delete: vi.fn(),
      bulkRetryOcr: vi.fn(),
      retryOcr: vi.fn(),
      getProcessedImage: vi.fn(),
      getThumbnail: vi.fn(),
      getDocumentRetryHistory: vi.fn(),
    },
    commentsService: {
      list: vi.fn(),
      getReplies: vi.fn(),
      create: vi.fn(),
      update: vi.fn(),
      delete: vi.fn(),
      getCount: vi.fn(),
    },
    sharedLinksService: {
      create: vi.fn(),
      listAll: vi.fn(),
      listByDocument: vi.fn(),
      revoke: vi.fn(),
    },
    labelService: {
      list: vi.fn(),
      create: vi.fn(),
      getDocumentLabels: vi.fn(),
      bulkAssign: vi.fn(),
    },
    labelLearningService: { suggestions: vi.fn(), refuse: vi.fn() },
    likenessService: { similar: vi.fn(), pairs: vi.fn(), decide: vi.fn() },
    sourcesService: {
      list: vi.fn(),
    },
    knowledgeService: {
      get: vi.fn(),
      update: vi.fn(),
      analyze: vi.fn(),
      link: vi.fn(),
      unlink: vi.fn(),
    },
    groupService: { list: vi.fn(), addDocuments: vi.fn(), removeDocument: vi.fn() },
    partyService: {
      catalogue: vi.fn(() => new Promise<never>(() => undefined)),
      ofDocument: vi.fn(() => new Promise<never>(() => undefined)),
      link: vi.fn(),
      unlink: vi.fn(),
      list: vi.fn(),
      settle: vi.fn(),
    },
    relationService: {
      namesIn: vi.fn(() => new Promise<unknown>(() => undefined)),
      resolve: vi.fn(() => new Promise<unknown>(() => undefined)),
    },
    searchService: { enhancedSearch: vi.fn() },
    photoService: { image: vi.fn() },
    apiErrorMessage: () => undefined,
    sharedLinksPublicService: {
      getMetadata: vi.fn(),
      verifyPassword: vi.fn(),
      downloadDocument: vi.fn(),
      viewDocument: vi.fn(),
    },
  };
}

export type ApiMock = ReturnType<typeof createApiMock>;

/** Default happy responses for everything the page touches besides the document itself. */
export function primeApi(m: ApiMock) {
  m.default.get.mockResolvedValue({ status: 200, data: [] });
  m.default.put.mockResolvedValue({ status: 200, data: {} });
  m.default.post.mockResolvedValue({ status: 200, data: {} });
  m.documentService.view.mockResolvedValue({ data: new Blob(['%PDF']) });
  m.documentService.getThumbnail.mockRejectedValue(new Error('none'));
  m.documentService.getDocumentRetryHistory.mockResolvedValue({
    data: { document_id: 'doc-1', retry_history: [], total_retries: 0 },
  });
  m.commentsService.list.mockResolvedValue({ data: [] });
  m.labelService.list.mockResolvedValue({ data: [] });
  m.labelService.getDocumentLabels.mockResolvedValue({ data: [] });
  m.labelService.bulkAssign.mockResolvedValue({ data: {} });
  m.labelLearningService.suggestions.mockResolvedValue({ data: { document_id: 'doc-1', mode: 'suggest', suggestions: [] } });
  m.likenessService.similar.mockResolvedValue({ data: { ready: true, similar: [], same_paper: [] } });
  m.sharedLinksService.listByDocument.mockResolvedValue({ data: [] });
  m.sourcesService.list.mockResolvedValue({ data: [] });
  m.knowledgeService.get.mockRejectedValue(new Error('none'));
  m.groupService.list.mockResolvedValue({ data: [] });
  window.localStorage.clear();
}

/** An axios-like rejection with an HTTP status. */
export function httpError(status: number, error?: string) {
  return Object.assign(new Error(`HTTP ${status}`), { response: { status, data: error ? { error } : {} } });
}
