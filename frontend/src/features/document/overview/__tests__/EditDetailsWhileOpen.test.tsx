import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import type { DocumentProfile } from '../../../../types/generated';

const service = vi.hoisted(() => ({ update: vi.fn() }));
vi.mock('../../../../services/api', () => ({ knowledgeService: service, apiErrorMessage: () => undefined }));

import { EditDetailsDialog } from '../EditDetailsDialog';

const PROFILE = {
  document_id: 'd1',
  name: 'scan.pdf',
  summary: null,
  document_type: null,
  correspondent: null,
  document_date: null,
  due_date: null,
  language: null,
  custom_metadata: {},
} as unknown as DocumentProfile;

const dialog = (profile: DocumentProfile, onClose = vi.fn()) => (
  <EditDetailsDialog isOpen onClose={onClose} profile={profile} onSaved={vi.fn()} />
);

test('an analysis that ends while the dialog is open is not overwritten by the untouched fields', async () => {
  const user = userEvent.setup();
  service.update.mockResolvedValue({ data: {} });
  const { rerender } = render(dialog(PROFILE));
  await user.type(screen.getByRole('textbox', { name: 'From' }), 'EVN');
  rerender(dialog({ ...PROFILE, name: 'Hóa đơn.pdf', summary: 'Tiền điện', document_type: 'invoice' }));
  await user.click(screen.getByRole('button', { name: /save/i }));
  await waitFor(() => expect(service.update).toHaveBeenCalledWith('d1', { correspondent: 'EVN' }));
});

test('a click beside the dialog does not throw the typing away', async () => {
  const user = userEvent.setup();
  const onClose = vi.fn();
  render(dialog(PROFILE, onClose));
  await user.type(screen.getByRole('textbox', { name: 'From' }), 'EVN');
  await user.click(screen.getByRole('dialog').parentElement!.parentElement!);
  expect(onClose).not.toHaveBeenCalled();
  expect(screen.getByRole('textbox', { name: 'From' })).toHaveValue('EVN');
});
