import { beforeEach, describe, expect, test, vi } from 'vitest';
import { MemoryRouter } from 'react-router-dom';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { CheckRun, LibraryFinding } from '../../../types/generated';
import { ToastProvider } from '../../../ui';
import LibraryCheckSection from '../library/LibraryCheckSection';

const service = vi.hoisted(() => ({
  status: vi.fn(),
  start: vi.fn(),
  stop: vi.fn(),
  findings: vi.fn(),
  replace: vi.fn(),
  accept: vi.fn(),
  removeLeftOver: vi.fn(),
}));
vi.mock('../../../services/api/libraryCheck', () => ({ libraryCheckService: service }));
const admin = vi.hoisted(() => ({ is: true }));
vi.mock('../shared/useIsAdmin', () => ({ useIsAdmin: () => admin.is }));

const run = (state: CheckRun['state'], checked = 10): CheckRun => ({
  id: 'r1',
  state,
  read_everything: false,
  started_at: '2026-12-01T00:00:00Z',
  finished_at: state === 'running' ? null : '2026-12-01T00:10:00Z',
  files_total: 40,
  files_checked: checked,
  files_skipped: 0,
  bytes_read: 0,
  pictures_made: 0,
});
const finding = (id: string, kind: LibraryFinding['kind'], name: string, found: number | null): LibraryFinding => ({
  id,
  kind,
  name,
  document_id: kind === 'left_over' ? null : `d-${id}`,
  owner: 'an',
  expected_size: 5,
  found_size: found,
  found_at: '2026-12-01T00:00:00Z',
});

function server(state: CheckRun | null, findings: LibraryFinding[] = [], remote = false) {
  service.status.mockResolvedValue({
    data: { run: state, missing: 0, damaged: 0, left_over: 0, left_over_size: 0, every_days: 30, remote_storage: remote },
  });
  service.findings.mockImplementation(async ({ kind }: { kind: string }) => {
    const of = findings.filter((f) => f.kind === kind);
    return { data: { findings: of, total: of.length } };
  });
}

const open = () =>
  render(
    <MemoryRouter>
      <ToastProvider>
        <LibraryCheckSection />
      </ToastProvider>
    </MemoryRouter>,
  );

beforeEach(() => {
  admin.is = true;
  [service.start, service.stop, service.replace, service.accept].forEach((call) => call.mockResolvedValue({ data: {} }));
  service.removeLeftOver.mockResolvedValue({ data: { removed: 1, kept: 0 } });
});

describe('the library check', () => {
  test('an admin starts it, sees how far it is and stops it', async () => {
    const user = userEvent.setup();
    server(null);
    open();
    expect(await screen.findByText('Not checked yet')).toBeInTheDocument();
    expect(screen.queryByText('Every file is there and undamaged')).not.toBeInTheDocument();
    server(run('running'));
    await user.click(screen.getByRole('button', { name: 'Check now' }));
    expect(service.start).toHaveBeenCalledWith(false);
    expect(await screen.findByText('10 of 40 files')).toBeInTheDocument();
    server(run('stopped'));
    await user.click(screen.getByRole('button', { name: 'Stop' }));
    expect(service.stop).toHaveBeenCalled();
    expect(await screen.findByRole('button', { name: 'Check now' })).toBeInTheDocument();
  });

  test('files in a bucket are read only when asked', async () => {
    const user = userEvent.setup();
    server(run('finished'), [], true);
    open();
    expect(await screen.findByText('Every file is there and undamaged')).toBeInTheDocument();
    await user.click(screen.getByRole('checkbox', { name: /every file in the bucket/ }));
    await user.click(screen.getByRole('button', { name: 'Check now' }));
    expect(service.start).toHaveBeenCalledWith(true);
  });

  test('a missing file is put back and a damaged one kept', async () => {
    const user = userEvent.setup();
    admin.is = false;
    server(run('finished'), [finding('1', 'missing', 'lease.pdf', null), finding('2', 'damaged', 'photo.jpg', 7), finding('3', 'damaged', 'broken.pdf', null)]);
    const { container } = open();
    const row = await screen.findByRole('row', { name: /lease\.pdf/ });
    expect(screen.queryByRole('button', { name: 'Check now' })).not.toBeInTheDocument();
    expect(within(row).queryByRole('button', { name: /Keep/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Keep “broken.pdf” as it is' })).not.toBeInTheDocument();
    const file = new File(['lease'], 'copy.pdf');
    service.replace.mockRejectedValueOnce({ response: { status: 400 } });
    await user.upload(container.querySelector<HTMLInputElement>('input[type="file"]')!, new File(['x'], 'x.pdf'));
    expect(await screen.findByText(/This is another file/)).toBeInTheDocument();
    await user.upload(container.querySelector<HTMLInputElement>('input[type="file"]')!, file);
    await waitFor(() => expect(service.replace).toHaveBeenCalledWith('1', file));
    expect(await screen.findByText('The file is back')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Keep “photo.jpg” as it is' }));
    expect(service.accept).toHaveBeenCalledWith('2');
  });

  test('several changed files are kept at once, but not those that are gone', async () => {
    const user = userEvent.setup();
    server(run('finished'), [finding('1', 'missing', 'lease.pdf', null), finding('2', 'damaged', 'a.jpg', 7), finding('3', 'damaged', 'b.jpg', 7)]);
    open();
    const table = await screen.findByRole('grid', { name: 'Files to look at' });
    await user.click(within(table).getAllByRole('checkbox')[0]);
    await user.click(within(screen.getByRole('toolbar')).getByRole('button', { name: 'Keep as it is' }));
    await waitFor(() => expect(service.accept.mock.calls).toEqual([['2'], ['3']]));
    expect(await screen.findByText('Kept as it is')).toBeInTheDocument();
  });

  test('files left over are deleted only when chosen and confirmed', async () => {
    const user = userEvent.setup();
    server(run('finished'), [finding('1', 'left_over', 'documents/a.pdf', 5), finding('2', 'left_over', 'documents/b.pdf', 5)]);
    open();
    const row = await screen.findByRole('row', { name: /a\.pdf/ });
    await user.click(within(row).getByRole('checkbox'));
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    expect(service.removeLeftOver).not.toHaveBeenCalled();
    const dialog = await screen.findByRole('alertdialog', { name: 'Delete this file left over?' });
    await user.click(within(dialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(service.removeLeftOver).toHaveBeenCalledWith(['1']));
  });
});
