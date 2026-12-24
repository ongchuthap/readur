import { beforeEach, describe, expect, test, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, useLocation } from 'react-router-dom';
import type { SavedFilter } from '../../../services/api';
import { NO_FILTERS, parseQuery, toParams, type LibraryQuery } from '../../library/urlState';
import { ToastProvider } from '../../../ui';
import { SaveFilterButton } from '../SaveFilterButton';
import { SavedFilterActions } from '../SavedFilterActions';
import { currentFilter, fromSaved, isSavable, savedFilterPath, toSaved } from '../savedQuery';

const service = vi.hoisted(() => ({ list: vi.fn(), create: vi.fn(), update: vi.fn(), delete: vi.fn() }));
vi.mock('../../../services/api', () => ({
  savedFilterService: service,
  groupsService: {},
  labelService: {},
  apiErrorMessage: () => null,
}));

const query = (search: string): LibraryQuery => parseQuery(new URLSearchParams(search));
const saved = (id: string, name: string, search: string): SavedFilter => ({
  id,
  name,
  query: toSaved(query(search)),
  document_count: 2,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
});

const EVERY_FILTER =
  'status=failed&type=pdf,other&labels=l1&group=g1&source=s1&from=2026-01-01&to=2026-02-01' +
  '&kind=Quyết định&issuer=Bộ Văn hóa, Thể thao&signer=Nguyễn A&number=12/QĐ&name=hoa don&dated=30&due=7&sort=document_date&order=asc';

describe('what is kept', () => {
  test('every filter comes back as it was', () => {
    const before = query(EVERY_FILTER);
    // A filter added later must be kept too.
    const unset = Object.keys(NO_FILTERS).filter((key) => {
      const value = before[key as keyof LibraryQuery];
      return value === null || (Array.isArray(value) && value.length === 0);
    });
    expect(unset.sort()).toEqual(['addedWithin', 'datedFrom', 'datedTo']);
    expect(toParams(fromSaved(toSaved(before))).toString()).toBe(toParams(before).toString());
  });

  test('words open the search page, filters alone the documents', () => {
    expect(savedFilterPath(saved('1', 'a', 'q=điện&mode=phrase&added=7'))).toMatch(/^\/search\?q=.*mode=phrase/);
    expect(savedFilterPath(saved('1', 'a', 'source=uploaded'))).toBe('/documents?source=uploaded');
  });

  test('a filter is recognised whatever the order of its values and the page', () => {
    const filters = [saved('1', 'a', 'type=pdf'), saved('2', 'b', 'type=pdf,image')];
    expect(currentFilter(query('type=image,pdf&page=3'), filters)?.id).toBe('2');
    expect(currentFilter(query('type=image'), filters)).toBeNull();
  });

  test('a group alone is not worth saving', () => {
    expect(isSavable(query('group=g1'))).toBe(false);
    expect(isSavable(query(''))).toBe(false);
    expect(isSavable(query('group=g1&type=pdf'))).toBe(true);
    expect(isSavable(query('q=điện'))).toBe(true);
  });
});

describe('saving and deleting', () => {
  beforeEach(() => vi.clearAllMocks());

  const renderAll = (search: string, filters: SavedFilter[]) =>
    render(
      <MemoryRouter>
        <ToastProvider>
          <SaveFilterButton query={query(search)} filters={filters} />
          {filters[0] ? <SavedFilterActions filter={filters[0]} filters={filters} /> : null}
          <Where />
        </ToastProvider>
      </MemoryRouter>,
    );
  const Where = () => {
    const { pathname, search } = useLocation();
    return <output aria-label="location">{pathname + search}</output>;
  };

  test('saves what is on screen under a name', async () => {
    service.create.mockResolvedValue({ data: saved('1', 'Hoá đơn', 'type=pdf') });
    const user = userEvent.setup();
    renderAll('type=pdf', []);
    await user.click(screen.getByRole('button', { name: 'Save filter' }));
    await user.type(await screen.findByRole('textbox', { name: /name/i }), 'Hoá đơn{Enter}');
    await waitFor(() => expect(service.create).toHaveBeenCalledTimes(1));
    expect(service.create.mock.calls[0][0]).toMatchObject({ name: 'Hoá đơn', query: { filters: { file_types: ['pdf'] } } });
  });

  test('a name in use changes that filter', async () => {
    service.update.mockResolvedValue({ data: saved('1', 'Hoá đơn', 'type=image') });
    const user = userEvent.setup();
    renderAll('type=image', [saved('1', 'Hoá đơn', 'type=pdf')]);
    await user.click(screen.getByRole('button', { name: 'Save filter' }));
    await user.type(await screen.findByRole('textbox', { name: /name/i }), 'hoá ĐƠN');
    await user.click(await screen.findByRole('button', { name: 'Replace' }));
    await waitFor(() => expect(service.update).toHaveBeenCalledWith('1', expect.objectContaining({ query: expect.anything() })));
    expect(service.create).not.toHaveBeenCalled();
  });

  test('nothing to save when it is saved already', () => {
    renderAll('type=pdf', [saved('1', 'Hoá đơn', 'type=pdf')]);
    expect(screen.queryByRole('button', { name: 'Save filter' })).toBeNull();
  });

  test('a rule starts with the filter', async () => {
    const user = userEvent.setup();
    renderAll('type=pdf', [saved('1', 'Hoá đơn', 'type=pdf')]);
    await user.click(screen.getByRole('button', { name: 'Filter actions' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Make a rule from it' }));
    expect(screen.getByRole('status', { name: 'location' })).toHaveTextContent('/settings/rules?type=pdf&new=1');
  });

  test('deleting asks first', async () => {
    service.delete.mockResolvedValue({});
    const user = userEvent.setup();
    renderAll('type=pdf', [saved('1', 'Hoá đơn', 'type=pdf')]);
    await user.click(screen.getByRole('button', { name: 'Filter actions' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Delete filter' }));
    expect(service.delete).not.toHaveBeenCalled();
    await user.click(await screen.findByRole('button', { name: /delete/i }));
    await waitFor(() => expect(service.delete).toHaveBeenCalledWith('1'));
  });
});
