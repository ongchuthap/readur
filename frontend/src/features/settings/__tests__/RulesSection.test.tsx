import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Rule } from '../../../services/api';
import { templateProblem, withVariable } from '../rules/template';
import RulesSection from '../rules/RulesSection';
import { ok, renderSettings } from './settingsTestUtils';

const service = vi.hoisted(() => ({
  list: vi.fn(),
  create: vi.fn(),
  update: vi.fn(),
  delete: vi.fn(),
  run: vi.fn(),
  preview: vi.fn(),
}));
vi.mock('../../../services/api', async (importOriginal) => {
  const mocked = await (await import('./apiMock')).mockApiModule(importOriginal);
  return { ...mocked, ruleService: service };
});
const facets = vi.hoisted(() => ({
  labels: [{ id: 'l1', name: 'Hóa đơn' }],
  sources: [],
  paper: { kinds: [{ value: 'Quyết định', count: 3 }], issuers: [], signers: [] },
}));
vi.mock('../../library/useLibraryData', () => ({ useFacets: () => facets }));
const groups = vi.hoisted(() => [
  { id: 'g1', name: 'Nhà', parent_id: null },
  { id: 'g2', name: 'Điện', parent_id: 'g1' },
]);
vi.mock('../../groups', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useGroups: () => groups,
}));

const rule = (more: Partial<Rule> = {}): Rule => ({
  id: 'r1',
  name: 'Tiền điện',
  query: { text: 'tiền điện', filters: { document_types: ['Quyết định'] } },
  actions: { label_ids: ['l1'], group_ids: ['g2'], rename: '{date} {type}', notify: true },
  enabled: true,
  existing: false,
  running: false,
  applied_count: 2,
  last_applied_at: '2026-01-01T00:00:00Z',
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
  ...more,
});

const render = (path = '/settings/rules') => renderSettings(<RulesSection />, { path });
const dialog = () => screen.findByRole('dialog', { name: /rule/ });

beforeEach(() => {
  vi.clearAllMocks();
  service.list.mockResolvedValue(ok([]));
  service.preview.mockResolvedValue(ok({ document_count: 0, examples: [] }));
  for (const change of [service.create, service.update, service.run]) change.mockResolvedValue(ok(rule()));
  service.delete.mockResolvedValue(ok(null, 204));
});

describe('rules', () => {
  it('says what each does and what it did', async () => {
    service.list.mockResolvedValue(ok([rule()]));
    render();
    const item = await screen.findByRole('listitem', { name: 'Tiền điện' });
    for (const words of ['tiền điện', 'Quyết định', 'Hóa đơn', 'Điện', '{date} {type}', 'Notify me']) {
      expect(within(item).getByText(words)).toBeInTheDocument();
    }
    expect(within(item).getByText(/Applied to 2 documents/)).toBeInTheDocument();
    expect(within(item).getByRole('link', { name: 'Show matching documents' })).toHaveAttribute(
      'href',
      expect.stringMatching(/^\/search\?q=/),
    );
  });

  it('is switched off, run and deleted', async () => {
    service.list.mockResolvedValue(ok([rule()]));
    const user = userEvent.setup();
    render();
    await user.click(await screen.findByRole('switch'));
    expect(service.update).toHaveBeenCalledWith('r1', { enabled: false });
    const choose = async (name: string | RegExp) => {
      await user.click(screen.getByRole('button', { name: 'Actions for “Tiền điện”' }));
      await user.click(await screen.findByRole('menuitem', { name }));
    };
    await choose(/Run for all/);
    expect(service.run).toHaveBeenCalledWith('r1');
    await choose('Delete');
    expect(service.delete).not.toHaveBeenCalled();
    const asked = await screen.findByRole('alertdialog');
    await user.click(within(asked).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(service.delete).toHaveBeenCalledWith('r1'));
  });

  it('a reminder of deadlines is one click and a save, and is for documents here already', async () => {
    const user = userEvent.setup();
    render();
    await user.click(await screen.findByRole('button', { name: 'Remind me of deadlines' }));
    const editor = await dialog();
    expect(within(editor).getByRole('checkbox', { name: /already here/ })).toBeChecked();
    await user.click(within(editor).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(service.create).toHaveBeenCalledTimes(1));
    expect(service.create.mock.calls[0]?.[0]).toMatchObject({
      name: 'Due within 7 days',
      query: { filters: { due_within_days: 7 } },
      actions: { notify: true },
      existing: true,
    });
  });

  it('starts with the filter it was opened with, and needs something to do', async () => {
    service.preview.mockResolvedValue(
      ok({
        document_count: 4,
        examples: [{ document_id: 'd1', name: 'scan.pdf', new_name: '2026 Quyết định.pdf' }],
      }),
    );
    const user = userEvent.setup();
    render(`/settings/rules?kind=${encodeURIComponent('Quyết định')}&new=1`);
    const editor = await dialog();
    expect(await within(editor).findByText('4 documents match now')).toBeInTheDocument();
    await user.type(within(editor).getByRole('textbox', { name: 'Name' }), 'Quyết định');
    const save = within(editor).getByRole('button', { name: 'Save' });
    expect(save).toBeDisabled();

    await user.click(within(editor).getByRole('button', { name: 'Year' }));
    await user.click(within(editor).getByRole('button', { name: 'Type' }));
    expect(within(editor).getByRole('textbox', { name: 'Name it' })).toHaveValue('{year} {type}');
    expect(await within(editor).findByText('2026 Quyết định.pdf')).toBeInTheDocument();
    await user.click(save);
    await waitFor(() => expect(service.create).toHaveBeenCalledTimes(1));
    expect(service.create.mock.calls[0]?.[0]).toMatchObject({
      query: { filters: { document_types: ['Quyết định'] } },
      actions: { rename: '{year} {type}' },
      existing: false,
    });
  });

  it('keeps what the server says when it refuses', async () => {
    service.create.mockRejectedValue({
      isAxiosError: true,
      response: { status: 409, data: { error: 'A rule with this name already exists' } },
    });
    const user = userEvent.setup();
    render();
    await user.click(await screen.findByRole('button', { name: 'Remind me of deadlines' }));
    const editor = await dialog();
    await user.click(within(editor).getByRole('button', { name: 'Save' }));
    expect(await within(editor).findByRole('alert')).toBeInTheDocument();
    expect(within(editor).getByRole('button', { name: 'Save' })).toBeEnabled();
  });
});

describe('name templates', () => {
  it('are checked as the server does', () => {
    expect(templateProblem('')).toBeNull();
    expect(templateProblem('{date} {type} - {subject}')).toBeNull();
    expect(templateProblem('{colour}')).toEqual({ kind: 'unknown', variable: 'colour' });
    expect(templateProblem('{date')).toEqual({ kind: 'open' });
    expect(templateProblem('Hóa đơn')).toEqual({ kind: 'fixed' });
  });

  it('grow by a part at a time', () => {
    expect(withVariable('', 'date')).toBe('{date}');
    expect(withVariable('{date}', 'type')).toBe('{date} {type}');
    expect(withVariable('{date} (', 'type')).toBe('{date} ({type}');
  });
});
