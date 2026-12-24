import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { installStorage, renderShell, setMedia } from './shellTestUtils';

const service = vi.hoisted(() => ({
  list: vi.fn(),
  markRead: vi.fn(),
  markAllRead: vi.fn(),
  delete: vi.fn(),
  deleteAll: vi.fn(),
}));
vi.mock('../../../services/api', () => ({
  default: { get: vi.fn(() => new Promise(() => {})) },
  api: { defaults: { headers: { common: {} } } },
  documentService: { enhancedSearch: vi.fn() },
  labelService: { list: vi.fn(() => new Promise(() => {})) },
  notificationService: service,
}));

const told = (id: string, title: string, more: object = {}) => ({
  id,
  user_id: 'u',
  notification_type: 'info',
  title,
  message: 'Luật “Nhắc hạn”',
  read: false,
  action_url: '/documents/d1',
  metadata: null,
  created_at: '2026-01-02T00:00:00Z',
  ...more,
});

beforeEach(() => {
  vi.clearAllMocks();
  setMedia();
  installStorage();
  service.list.mockResolvedValue({
    data: [told('n1', 'Đến hạn 25/12/2026'), told('n2', 'Giỗ ông', { read: true, action_url: 'https://elsewhere.example' })],
  });
  for (const send of [service.markRead, service.markAllRead, service.delete, service.deleteAll]) {
    send.mockResolvedValue({});
  }
});

const open = async (user: ReturnType<typeof userEvent.setup>, name: string) => {
  await user.click(await screen.findByRole('button', { name }));
  return screen.findByRole('dialog', { name: 'Notifications' });
};

describe('what the server tells of', () => {
  it('is under the bell with what happened here', async () => {
    const user = userEvent.setup();
    renderShell({ notifications: [{ type: 'success', title: 'Upload complete', message: '3 files added' }] });
    const panel = await open(user, 'Notifications, 2 unread');
    const titles = within(panel).getAllByRole('listitem');
    expect(titles[0]).toHaveTextContent('Upload complete');
    expect(titles[1]).toHaveTextContent('Đến hạn 25/12/2026');
  });

  it('opens what it is about and is read then', async () => {
    const user = userEvent.setup();
    renderShell();
    const panel = await open(user, 'Notifications, 1 unread');
    await user.click(within(panel).getByRole('button', { name: /: Đến hạn/ }));
    expect(service.markRead).toHaveBeenCalledWith('n1');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Notifications' })).toBeNull());
    expect(screen.getByRole('button', { name: 'Notifications' })).toBeInTheDocument();
  });

  it('never leads to another site', async () => {
    const user = userEvent.setup();
    renderShell();
    const panel = await open(user, 'Notifications, 1 unread');
    await user.click(within(panel).getByRole('button', { name: /: Giỗ ông/ }));
    expect(panel).toBeInTheDocument();
  });

  it('is cleared on the server too, and comes back when that fails', async () => {
    const user = userEvent.setup();
    renderShell();
    const panel = await open(user, 'Notifications, 1 unread');
    await user.click(within(panel).getByRole('button', { name: 'Dismiss Giỗ ông' }));
    expect(service.delete).toHaveBeenCalledWith('n2');
    expect(within(panel).getAllByRole('listitem')).toHaveLength(1);
    service.deleteAll.mockRejectedValue(new Error('offline'));
    await user.click(within(panel).getByRole('button', { name: 'Clear all' }));
    await waitFor(() => expect(within(panel).getAllByRole('listitem')).toHaveLength(2));
  });
});
