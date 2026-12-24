import { beforeEach, describe, expect, test, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { TrashedDocument } from '../../../types/generated';
import { Button, ToastProvider } from '../../../ui';
import { DOCUMENTS_RESTORED_EVENT } from '../../shell/documentEvents';
import { DeletionNote } from '../DeletionNote';
import TrashPage from '../TrashPage';
import { useDeletedToast } from '../useTrash';

const service = vi.hoisted(() => ({ list: vi.fn(), restore: vi.fn(), purge: vi.fn(), empty: vi.fn() }));
vi.mock('../../../services/api/trash', () => ({ trashService: service }));
// The lists beside the page have tests of their own.
vi.mock('../../library/LibraryRail', () => ({ LibraryRail: () => null }));
vi.mock('../../savedFilters', () => ({ useSavedFilters: () => null }));

const inDays = (days: number) => new Date(Date.now() + days * 86_400_000 - 60_000).toISOString();
const trashed = (id: string, name: string, left: number): TrashedDocument => ({
  id,
  name,
  file_size: 2048,
  mime_type: 'application/pdf',
  deleted_at: inDays(left - 30),
  purge_at: inDays(left),
  reason: 'deleted by user',
  owner: 'an',
});
const holds = (...documents: TrashedDocument[]) =>
  service.list.mockResolvedValue({ data: { documents, total: documents.length, total_size: 2048 * documents.length, keep_days: 30 } });

const open = () =>
  render(
    <MemoryRouter>
      <ToastProvider>
        <TrashPage />
      </ToastProvider>
    </MemoryRouter>,
  );

beforeEach(() => {
  holds(trashed('d1', 'lease.pdf', 12), trashed('d2', 'invoice.pdf', 0));
  service.restore.mockImplementation(async (ids: string[]) => ({
    data: { restored: ids.map((id) => ({ id, name: id, left_out: 0 })), failed: [] },
  }));
  service.purge.mockResolvedValue({ data: { purged: 1 } });
  service.empty.mockResolvedValue({ data: { purged: 2 } });
});

describe('the trash page', () => {
  test('lists what can be restored and for how long', async () => {
    open();
    const row = await screen.findByRole('row', { name: /lease\.pdf/ });
    expect(within(row).getByText('12 days')).toBeInTheDocument();
    expect(within(screen.getByRole('row', { name: /invoice\.pdf/ })).getByText('Last day')).toBeInTheDocument();
  });

  test('restores one and tells every list', async () => {
    const user = userEvent.setup();
    const told = vi.fn();
    window.addEventListener(DOCUMENTS_RESTORED_EVENT, told);
    open();
    await user.click(await screen.findByRole('button', { name: 'Restore “lease.pdf”' }));
    expect(service.restore).toHaveBeenCalledWith(['d1']);
    expect(await screen.findByText('1 document restored')).toBeInTheDocument();
    expect(told).toHaveBeenCalled();
    window.removeEventListener(DOCUMENTS_RESTORED_EVENT, told);
  });

  test('says why a document did not come back', async () => {
    const user = userEvent.setup();
    service.restore.mockResolvedValue({ data: { restored: [], failed: [{ id: 'd1', message: 'x', existing_document_id: 'd9' }] } });
    open();
    await user.click(await screen.findByRole('button', { name: 'Restore “lease.pdf”' }));
    expect(await screen.findByText('The same file is already in your documents.')).toBeInTheDocument();
  });

  test('asks before deleting for good', async () => {
    const user = userEvent.setup();
    open();
    await user.click(await screen.findByRole('button', { name: 'Delete “lease.pdf” for good' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Delete this document for good?' });
    expect(service.purge).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole('button', { name: 'Delete for good' }));
    await waitFor(() => expect(service.purge).toHaveBeenCalledWith(['d1']));
    await waitFor(() => expect(screen.queryByRole('alertdialog', { name: /for good\?/ })).not.toBeInTheDocument());

    await user.click(screen.getByRole('button', { name: 'Empty trash' }));
    const second = await screen.findByRole('alertdialog', { name: 'Empty the trash?' });
    expect(within(second).getByText(/2 documents are deleted/)).toBeInTheDocument();
    holds();
    await user.click(within(second).getByRole('button', { name: 'Empty trash' }));
    expect(await screen.findByText('The trash is empty')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Empty trash' })).not.toBeInTheDocument();
  });
});

function Deleted({ inTrash }: { inTrash: boolean }) {
  const say = useDeletedToast();
  return <Button onPress={() => say({ title: 'Gone', ids: ['d1', 'd2'], inTrash })}>Delete</Button>;
}

describe('after a deletion', () => {
  test('Undo restores all of it', async () => {
    const user = userEvent.setup();
    render(<ToastProvider><Deleted inTrash /></ToastProvider>);
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    await user.click(await screen.findByRole('button', { name: 'Undo' }));
    expect(service.restore).toHaveBeenCalledWith(['d1', 'd2']);
  });

  test('nothing is offered when the server keeps no trash', async () => {
    const user = userEvent.setup();
    service.list.mockResolvedValue({ data: { documents: [], total: 0, total_size: 0, keep_days: 0 } });
    render(<ToastProvider><Deleted inTrash={false} /><DeletionNote /></ToastProvider>);
    expect(await screen.findByText(/cannot be undone/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    expect(await screen.findByText('Gone')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Undo' })).not.toBeInTheDocument();
  });
});
