import { beforeEach, describe, expect, test, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import type { DocumentBrief, NearDuplicate } from '../../../services/api';
import { ToastProvider } from '../../../ui';
import { NearDuplicatesList } from '../NearDuplicatesList';
import { SamePaperNotice } from '../SamePaperNotice';
import { SimilarList } from '../SimilarList';

const service = vi.hoisted(() => ({ similar: vi.fn(), pairs: vi.fn(), decide: vi.fn() }));
const documents = vi.hoisted(() => ({ delete: vi.fn() }));
vi.mock('../../../services/api', () => ({
  likenessService: service,
  documentService: documents,
  photoService: {},
  apiErrorMessage: () => null,
}));
vi.mock('../../../services/api/trash', () => ({
  trashService: { list: () => Promise.resolve({ data: { documents: [], total: 0, total_size: 0, keep_days: 30 } }) },
}));
vi.mock('../../document/reading/DocumentViewer', () => ({
  DocumentViewer: ({ filename }: { filename: string }) => <div>file of {filename}</div>,
}));

const answer = <T,>(data: T) => Promise.resolve({ data });
const brief = (id: string, created_at = '2026-01-02T00:00:00Z'): DocumentBrief => ({
  id,
  name: `${id}.pdf`,
  mime_type: 'application/pdf',
  file_size: 1,
  document_type: 'Hoá đơn',
  correspondent: null,
  document_date: '2026-01-01',
  created_at,
});
const PAIR: NearDuplicate = { first: brief('scan'), second: brief('copy', '2026-02-02T00:00:00Z'), likeness: 0.97 };
const show = (ui: React.ReactElement) =>
  render(
    <MemoryRouter>
      <ToastProvider>{ui}</ToastProvider>
    </MemoryRouter>,
  );
const press = (name: string | RegExp) => userEvent.click(screen.getByRole('button', { name }));

beforeEach(() => {
  vi.clearAllMocks();
  service.decide.mockImplementation(() => answer(null));
  documents.delete.mockImplementation(() => answer(null));
});

describe('pairs that may be one paper', () => {
  test('two papers are remembered and nothing is deleted', async () => {
    service.pairs.mockReturnValueOnce(answer({ pairs: [PAIR], total: 1, pending: 0 }));
    service.pairs.mockReturnValue(answer({ pairs: [], total: 0, pending: 0 }));
    show(<NearDuplicatesList />);
    await userEvent.click(await screen.findByRole('button', { name: 'Compare scan.pdf with copy.pdf' }));
    const dialog = screen.getByRole('dialog', { name: 'Is this the same paper?' });
    expect(within(dialog).getByText('file of scan.pdf')).toBeInTheDocument();
    expect(within(dialog).getByText('file of copy.pdf')).toBeInTheDocument();
    expect(within(dialog).queryByRole('button', { name: 'Delete this one' })).not.toBeInTheDocument();
    await press('Not the same');
    expect(service.decide).toHaveBeenCalledWith('scan', 'copy', 'different');
    await waitFor(() => expect(screen.queryByText('Perhaps the same paper')).not.toBeInTheDocument());
    expect(documents.delete).not.toHaveBeenCalled();
  });

  test('one of the same is deleted only after it was confirmed, and can come back', async () => {
    service.pairs.mockReturnValue(answer({ pairs: [PAIR], total: 1, pending: 0 }));
    show(<NearDuplicatesList />);
    await userEvent.click(await screen.findByRole('button', { name: /^Compare scan/ }));
    await press('The same paper');
    expect(service.decide).toHaveBeenCalledWith('scan', 'copy', 'same');
    const copy = await screen.findByRole('region', { name: 'copy.pdf' });
    await userEvent.click(within(copy).getByRole('button', { name: 'Delete this one' }));
    expect(documents.delete).not.toHaveBeenCalled();
    await userEvent.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Delete' }));
    expect(documents.delete).toHaveBeenCalledWith('copy');
    expect(await screen.findByRole('button', { name: 'Undo' })).toBeVisible();
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  test('an answer that was not stored leaves the question open', async () => {
    service.decide.mockImplementation(() => Promise.reject(new Error('offline')));
    service.pairs.mockReturnValue(answer({ pairs: [PAIR], total: 1, pending: 0 }));
    show(<NearDuplicatesList />);
    await userEvent.click(await screen.findByRole('button', { name: /^Compare scan/ }));
    await press('The same paper');
    expect(await screen.findByText('Could not save your answer')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Delete this one' })).not.toBeInTheDocument();
  });
});

test('a document says when it may be stored twice', async () => {
  const reload = vi.fn();
  const onDeleted = vi.fn();
  const own = { id: 'own', original_filename: 'own.pdf', mime_type: 'application/pdf', file_size: 1, created_at: '2026-03-01T00:00:00Z' };
  const found = { ready: true, similar: [], same_paper: [{ document: brief('scan'), likeness: 0.9 }] };
  show(<SamePaperNotice document={own} known={{ document_type: 'Công văn' }} similar={{ found, reload }} onDeleted={onDeleted} />);
  expect(screen.getByText('Also as “scan.pdf”')).toBeInTheDocument();
  await press('Compare');
  expect(screen.getByText('Công văn')).toBeInTheDocument();
  await press('The same paper');
  await userEvent.click(await screen.findByRole('button', { name: 'Keep both' }));
  expect(reload).toHaveBeenCalled();
  expect(onDeleted).not.toHaveBeenCalled();
});

test('similar documents link to each other, five at first', async () => {
  const similar = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => ({ document: brief(id), likeness: 0.5 }));
  show(<SimilarList found={{ ready: true, similar, same_paper: [] }} />);
  expect(screen.getAllByRole('link')).toHaveLength(5);
  expect(screen.getByRole('link', { name: 'a.pdf' })).toHaveAttribute('href', expect.stringContaining('document=a'));
  await press('Show all 6');
  expect(screen.getAllByRole('link')).toHaveLength(6);
});
