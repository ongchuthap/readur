import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import * as apiModule from '../../../../services/api';
import type { DocumentKnowledge, DocumentProfile } from '../../../../types/generated';
import { primeApi, type ApiMock } from '../../__tests__/mockApi';
import { makeDocument, makeOcr, renderDrawer, stubObjectUrls } from '../../__tests__/testUtils';

vi.mock('../../../../services/api', async () => (await import('../../__tests__/mockApi')).createApiMock());
vi.mock('../../../board/litStore', () => ({ acknowledge: vi.fn() }));
vi.mock('../../../../components/RetryHistoryModal', () => ({ RetryHistoryModal: () => null }));

const m = apiModule as unknown as ApiMock;

const knowledge = (profile: Partial<DocumentProfile> = {}, rest: Partial<DocumentKnowledge> = {}): DocumentKnowledge => ({
  profile: {
    document_id: 'doc-1',
    name: 'invoice.pdf',
    source_filename: null,
    suggested_name: '2026-12 Hóa đơn điện EVN.pdf',
    summary: 'Tiền điện tháng 12.',
    document_type: 'invoice',
    correspondent: 'EVN',
    document_number: 'HD-2041',
    document_date: '2026-12-05',
    due_date: '2026-12-25',
    signer: null,
    language: 'vi',
    custom_metadata: { project: 'nhà' },
    locked_fields: [],
    ai_model: 'small',
    ai_input_truncated: false,
    analyzed_at: '2026-12-20T00:00:00Z',
    analysis_status: 'completed',
    analysis_error: null,
    ...profile,
  },
  entities: [
    { kind: 'organization', name: 'EVN' },
    { kind: 'identifier', name: 'HD-2041' },
  ],
  links: [
    { id: 'k-1', document_id: 'doc-2', document_name: 'contract.pdf', origin: 'auto', reason: 'HD-2041', created_at: '' },
  ],
  group_ids: ['g-1'],
  ...rest,
});

async function openOverview() {
  renderDrawer();
  // The first test also loads the drawer's code.
  await screen.findByRole('dialog', { name: 'invoice.pdf' }, { timeout: 5000 });
  await userEvent.click(screen.getByRole('tab', { name: 'Overview' }));
}

beforeEach(() => {
  stubObjectUrls();
  primeApi(m);
  m.documentService.getById.mockResolvedValue({ data: makeDocument() });
  m.documentService.getOcrText.mockResolvedValue({ data: makeOcr() });
  m.knowledgeService.get.mockResolvedValue({ data: knowledge() });
  m.groupService.list.mockResolvedValue({
    data: [{ id: 'g-1', name: 'Hóa đơn', parent_id: null, document_count: 1, created_at: '', updated_at: '' }],
  });
});

describe('document overview', () => {
  it('shows what is known, what it is linked to and why', async () => {
    await openOverview();
    const about = await screen.findByRole('region', { name: 'About' });
    expect(within(about).getByText('Tiền điện tháng 12.')).toBeInTheDocument();
    const links = screen.getByRole('region', { name: 'Linked documents' });
    expect(within(links).getByRole('link', { name: 'contract.pdf' })).toBeInTheDocument();
    expect(links).toHaveTextContent('Both mention HD-2041');
    expect(within(screen.getByRole('region', { name: 'Groups' })).getByRole('link', { name: 'Hóa đơn' })).toHaveAttribute(
      'href',
      '/documents?group=g-1',
    );
    expect(screen.getByText('Vietnamese')).toBeInTheDocument();
    expect(screen.getByText('nhà')).toBeInTheDocument();
  });

  it('says of a paper without a model what it is and that this was read from it', async () => {
    const read = {
      ai_model: null,
      analyzed_at: null,
      document_type: 'Quyết định',
      document_number: '1204/QĐ-UBND',
      signer: 'Nguyễn Văn Bưởi',
    };
    m.knowledgeService.get.mockResolvedValue({ data: knowledge(read) });
    await openOverview();
    expect(await screen.findByText('1204/QĐ-UBND')).toBeInTheDocument();
    expect(screen.getByText('Signed by')).toBeInTheDocument();
    expect(screen.getByText('Nguyễn Văn Bưởi')).toBeInTheDocument();
    expect(screen.getByText(/Read from the document itself/)).toBeInTheDocument();
  });

  it('does not call read what was entered by hand', async () => {
    const own = {
      ai_model: null,
      analyzed_at: null,
      document_number: '77/HĐ',
      locked_fields: ['document_type', 'correspondent', 'document_number', 'document_date', 'due_date'],
    };
    m.knowledgeService.get.mockResolvedValue({ data: knowledge(own) });
    await openOverview();
    expect(await screen.findByText('77/HĐ')).toBeInTheDocument();
    expect(screen.queryByText(/Read from the document itself/)).not.toBeInTheDocument();
  });

  it('takes over the suggested name', async () => {
    m.knowledgeService.update.mockResolvedValue({ data: knowledge({ name: '2026-12 Hóa đơn điện EVN.pdf' }) });
    await openOverview();
    await userEvent.click(await screen.findByRole('button', { name: 'Use this name' }));
    expect(m.knowledgeService.update).toHaveBeenCalledWith('doc-1', { name: '2026-12 Hóa đơn điện EVN.pdf' });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Use this name' })).toBeNull());
  });

  it('does not suggest another name for a document the user named', async () => {
    m.knowledgeService.get.mockResolvedValue({ data: knowledge({ name: 'mine.pdf', locked_fields: ['name'] }) });
    await openOverview();
    await screen.findByRole('region', { name: 'About' });
    expect(screen.queryByText('Suggested name')).toBeNull();
  });

  it('removes a link and re-reads the document', async () => {
    m.knowledgeService.unlink.mockResolvedValue({});
    await openOverview();
    const button = await screen.findByRole('button', { name: 'Remove link to contract.pdf' });
    m.knowledgeService.get.mockResolvedValue({ data: knowledge({}, { links: [] }) });
    await userEvent.click(button);
    expect(m.knowledgeService.unlink).toHaveBeenCalledWith('k-1');
    expect(await screen.findByText('No linked documents')).toBeInTheDocument();
  });

  it('says why an analysis failed and offers another', async () => {
    m.knowledgeService.get.mockResolvedValue({
      data: knowledge({ analysis_status: 'failed', analysis_error: 'model not found', analyzed_at: null }),
    });
    m.knowledgeService.analyze.mockResolvedValue({});
    await openOverview();
    expect(await screen.findByText('model not found')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Analyse' }));
    expect(m.knowledgeService.analyze).toHaveBeenCalledWith('doc-1');
  });
});
