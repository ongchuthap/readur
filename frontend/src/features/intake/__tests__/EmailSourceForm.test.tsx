import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../../services/api', async () => (await import('./intakeMocks')).apiModule);

import { SourceForm } from '../connections/form/SourceForm';
import type { SourceResponse } from '../../../services/api';
import { ok, serveDefaults, sourcesService } from './intakeMocks';
import { renderIntake, resetIntakeState, source } from './intakeTestUtils';

function renderForm(existing?: Record<string, unknown>) {
  renderIntake(
    <SourceForm
      isOpen
      onOpenChange={vi.fn()}
      source={existing ? (existing as unknown as SourceResponse) : null}
      onSaved={vi.fn()}
    />,
  );
}

const field = (name: RegExp | string) => screen.getByRole('textbox', { name });
const press = (user: ReturnType<typeof userEvent.setup>, name: string) =>
  user.click(screen.getByRole('button', { name }));

async function fillMailbox(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('radio', { name: /mailbox/i }));
  await user.type(field(/^name/i), 'Invoices');
  await user.type(field(/^server/i), 'imap.example.com');
  await user.type(field(/username/i), 'an@example.com');
  await user.type(screen.getByLabelText(/^password/i), 'app password');
}

beforeEach(() => {
  resetIntakeState();
  serveDefaults();
});

describe('SourceForm: mailbox', () => {
  it('saves a mailbox, counting what was typed but not added', async () => {
    const user = userEvent.setup();
    renderForm();
    await fillMailbox(user);
    await user.type(field('Only files named'), '*.pdf');
    await press(user, 'Add connection');
    await waitFor(() => expect(sourcesService.create).toHaveBeenCalled());
    const sent = vi.mocked(sourcesService.create).mock.calls[0][0];
    expect(sent.source_type).toBe('email');
    expect(sent.config).toMatchObject({
      host: 'imap.example.com',
      port: 993,
      encryption: 'tls',
      username: 'an@example.com',
      password: 'app password',
      watch_folders: ['INBOX'],
      file_patterns: ['*.pdf'],
      max_age_days: 30,
      after_import: 'nothing',
    });
    expect(sent.config).not.toHaveProperty('file_extensions');
  });

  it('asks for what is missing', async () => {
    const user = userEvent.setup();
    renderForm();
    await user.click(screen.getByRole('radio', { name: /mailbox/i }));
    await press(user, 'Add connection');
    expect(sourcesService.create).not.toHaveBeenCalled();
    expect(field(/^server/i)).toBeInvalid();
    expect(screen.getByLabelText(/^password/i)).toBeInvalid();
  });

  it('offers the folders of the mailbox after a test', async () => {
    const user = userEvent.setup();
    vi.mocked(sourcesService.testConnection).mockResolvedValue(
      ok({ success: true, message: 'x', code: null, folders: ['INBOX', 'Hóa đơn', 'Done'] }) as never,
    );
    renderForm();
    await fillMailbox(user);
    await press(user, 'Test connection');
    const folders = await screen.findByRole('group', { name: 'Mail folders' });
    expect(within(folders).getByRole('checkbox', { name: 'INBOX' })).toBeChecked();
    await user.click(within(folders).getByRole('checkbox', { name: 'Hóa đơn' }));
    await press(user, 'Add connection');
    await waitFor(() => expect(sourcesService.create).toHaveBeenCalled());
    const sent = vi.mocked(sourcesService.create).mock.calls[0][0];
    expect(sent.config).toMatchObject({ watch_folders: ['INBOX', 'Hóa đơn'] });
  });

  it('says in plain words why a test failed', async () => {
    const user = userEvent.setup();
    vi.mocked(sourcesService.testConnection).mockResolvedValue(
      ok({ success: false, message: 'raw words of the server', code: 'app_password', folders: [] }) as never,
    );
    renderForm();
    await fillMailbox(user);
    await press(user, 'Test connection');
    expect(await screen.findByText(/wants an app password/i)).toBeInTheDocument();
    expect(screen.queryByText(/raw words/)).not.toBeInTheDocument();
  });

  it('keeps the stored password when it is left blank', async () => {
    const user = userEvent.setup();
    renderForm(
      source('mail', {
        source_type: 'email',
        config: { host: 'imap.example.com', port: 993, encryption: 'tls', username: 'an@example.com', has_password: true, watch_folders: ['INBOX'] },
      }),
    );
    await press(user, 'Save changes');
    await waitFor(() => expect(sourcesService.update).toHaveBeenCalled());
    const sent = vi.mocked(sourcesService.update).mock.calls[0][1];
    expect(sent.config).not.toHaveProperty('password');
    expect(sent.config).toMatchObject({ host: 'imap.example.com' });
  });
});
