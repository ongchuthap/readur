import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import i18n from 'i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import api, { documentService, labelService } from '../../../services/api';
import { NARROW, installStorage, renderShell, setMedia } from './shellTestUtils';

vi.mock('../../../services/api', () => ({
  default: { get: vi.fn() },
  api: { defaults: { headers: { common: {} } } },
  documentService: { enhancedSearch: vi.fn() },
  labelService: { list: vi.fn() },
}));

vi.mock('../../document/drawer/DocumentDrawer', () => ({
  default: ({ id, isOpen }: { id: string; isOpen: boolean }) => (isOpen ? <div role="dialog" aria-label={`Document ${id}`} /> : null),
}));

const mockedGet = vi.mocked(api.get);
const mockedLabels = vi.mocked(labelService.list);
const mockedSearch = vi.mocked(documentService.enhancedSearch);

const location = () => screen.getByRole('status', { name: 'location' });

beforeEach(() => {
  setMedia();
  installStorage();
  document.documentElement.removeAttribute('data-theme');
  // Unresolved by default, so nothing updates outside act() in unrelated tests.
  mockedGet.mockReturnValue(new Promise(() => {}) as never);
  mockedSearch.mockResolvedValue({ data: { documents: [], total: 0 } } as never);
  mockedLabels.mockReturnValue(new Promise(() => {}) as never);
});

describe('document drawer', () => {
  it('opens over whatever page names a document in ?document=', async () => {
    renderShell({ path: '/home?document=d1', page: <p>Home page</p> });
    expect(await screen.findByRole('dialog', { name: 'Document d1' })).toBeInTheDocument();
    expect(screen.getByText('Home page')).toBeInTheDocument();
  });

  it('shows no drawer without ?document=', async () => {
    renderShell({ path: '/home', page: <p>Home page</p> });
    await screen.findByText('Home page');
    expect(screen.queryByRole('dialog', { name: /Document/ })).not.toBeInTheDocument();
  });
});

describe('AppShell layout', () => {
  it('has header, main and navigation landmarks and a skip link to main', () => {
    renderShell();
    expect(screen.getByRole('banner')).toBeInTheDocument();
    const main = screen.getByRole('main');
    expect(main).toHaveAttribute('id', 'main');
    expect(screen.getByRole('navigation', { name: 'Main' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Skip to content' })).toHaveAttribute('href', '#main');
  });

  it('renders the wordmark as a link home', () => {
    renderShell({ path: '/settings' });
    expect(screen.getByRole('link', { name: 'Readur home' })).toHaveAttribute('href', '/home');
  });

  it('renders the matched page inside main', () => {
    renderShell({ path: '/documents', page: <p>Page body</p> });
    expect(within(screen.getByRole('main')).getByText('Page body')).toBeInTheDocument();
  });
});

describe('primary navigation', () => {
  it("shows where the user's things are, in order", () => {
    renderShell();
    const links = within(screen.getByRole('navigation', { name: 'Main' })).getAllByRole('link');
    expect(links.map((l) => [l.textContent, l.getAttribute('href')])).toEqual([
      ['Home', '/home'],
      ['Documents', '/documents'],
      ['Photos', '/photos'],
      ['Contacts', '/people'],
      ['Map', '/map'],
    ]);
  });

  it.each([
    ['/home', 'Home'],
    ['/documents/abc', 'Documents'],
    ['/search', 'Documents'],
    ['/people', 'Contacts'],
    ['/organizations', 'Contacts'],
    ['/map', 'Map'],
  ])('marks the current destination for %s', (path, name) => {
    renderShell({ path });
    const links = within(screen.getByRole('navigation', { name: 'Main' })).getAllByRole('link');
    expect(links.filter((l) => l.getAttribute('aria-current') === 'page').map((l) => l.textContent)).toEqual([name]);
  });

  it('marks none on a page behind the account menu', () => {
    renderShell({ path: '/settings/labels' });
    const links = within(screen.getByRole('navigation', { name: 'Main' })).getAllByRole('link');
    expect(links.some((l) => l.hasAttribute('aria-current'))).toBe(false);
  });

  it('moves aria-current when navigating', async () => {
    const user = userEvent.setup();
    renderShell({ path: '/home' });
    const nav = screen.getByRole('navigation', { name: 'Main' });
    await user.click(within(nav).getByRole('link', { name: 'Photos' }));
    expect(location()).toHaveTextContent('/photos');
    expect(within(nav).getByRole('link', { name: 'Photos' })).toHaveAttribute('aria-current', 'page');
    expect(within(nav).getByRole('link', { name: 'Home' })).not.toHaveAttribute('aria-current');
  });
});

describe('command palette', () => {
  it('opens with Meta+K and Ctrl+K', async () => {
    const user = userEvent.setup();
    renderShell();
    expect(screen.queryByRole('dialog', { name: 'Command palette' })).not.toBeInTheDocument();
    await user.keyboard('{Meta>}k{/Meta}');
    expect(await screen.findByRole('dialog', { name: 'Command palette' })).toBeInTheDocument();
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Command palette' })).not.toBeInTheDocument());
    await user.keyboard('{Control>}k{/Control}');
    expect(await screen.findByRole('dialog', { name: 'Command palette' })).toBeInTheDocument();
  });

  it('opens from the search trigger, which shows a shortcut hint', async () => {
    const user = userEvent.setup();
    renderShell();
    const trigger = screen.getByRole('button', { name: 'Find anything' });
    expect(trigger).toHaveAttribute('aria-keyshortcuts', 'Meta+K Control+K');
    expect(within(trigger).getByText(/K$/)).toBeInTheDocument();
    await user.click(trigger);
    expect(await screen.findByRole('dialog', { name: 'Command palette' })).toBeInTheDocument();
  });

  it('lists destinations on open and navigates to the chosen one', async () => {
    const user = userEvent.setup();
    renderShell({ path: '/home' });
    await user.click(screen.getByRole('button', { name: 'Find anything' }));
    const intake = await screen.findByRole('menuitem', { name: 'Intake' });
    await user.click(intake);
    expect(location()).toHaveTextContent('/intake');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Command palette' })).not.toBeInTheDocument());
  });

  it('offers intake and settings sections', async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click(screen.getByRole('button', { name: 'Find anything' }));
    await user.keyboard('attention');
    await user.click(await screen.findByRole('menuitem', { name: /Needs attention/ }));
    expect(location()).toHaveTextContent('/intake?section=attention');

    await user.click(screen.getByRole('button', { name: 'Find anything' }));
    await user.keyboard('labels');
    await user.click(await screen.findByRole('menuitem', { name: /^Labels/ }));
    expect(location()).toHaveTextContent('/settings/labels');
  });

  it('searches documents with a limit of 8 and opens the chosen one', async () => {
    mockedSearch.mockResolvedValue({
      data: {
        documents: [{ id: 'd1', filename: 'inv.pdf', original_filename: 'Invoice March.pdf', snippets: [{ text: 'total due' }] }],
        total: 1,
      },
    } as never);
    const storage = installStorage();
    const user = userEvent.setup();
    renderShell();
    await user.click(screen.getByRole('button', { name: 'Find anything' }));
    await user.keyboard('invoice');
    const doc = await screen.findByRole('menuitem', { name: /Invoice March\.pdf/ });
    expect(mockedSearch).toHaveBeenCalledWith(expect.objectContaining({ query: 'invoice', limit: 8 }));
    await user.click(doc);
    expect(location()).toHaveTextContent('/home?document=d1');
    expect(JSON.parse(storage.getItem('recentSearches') ?? '[]')).toEqual(['invoice']);
  });

  it('offers the full results page even when document search fails', async () => {
    mockedSearch.mockRejectedValue(new Error('down'));
    const user = userEvent.setup();
    renderShell();
    await user.click(screen.getByRole('button', { name: 'Find anything' }));
    await user.keyboard('tax');
    await user.click(await screen.findByRole('menuitem', { name: /Show all results for “tax”/ }));
    expect(location()).toHaveTextContent('/search?q=tax');
  });

  it('shows recent searches from the shared storage key', async () => {
    const storage = installStorage();
    storage.setItem('recentSearches', JSON.stringify(['contract', 'receipt']));
    const user = userEvent.setup();
    renderShell();
    await user.click(screen.getByRole('button', { name: 'Find anything' }));
    const recent = await screen.findByRole('menuitem', { name: 'receipt' });
    expect(mockedSearch).not.toHaveBeenCalled();
    await user.click(recent);
    expect(location()).toHaveTextContent('/search?q=receipt');
    expect(JSON.parse(storage.getItem('recentSearches') ?? '[]')).toEqual(['receipt', 'contract']);
  });
});

const openAccount = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(screen.getByRole('button', { name: /^Account menu/ }));
  return screen.findByRole('menu', { name: /^Account menu/ });
};

describe('appearance', () => {
  it('switches between light and dark from the account menu', async () => {
    const user = userEvent.setup();
    renderShell();
    expect(document.documentElement.dataset.theme).toBe('light');
    await user.click(within(await openAccount(user)).getByRole('menuitem', { name: 'Switch to dark mode' }));
    expect(document.documentElement.dataset.theme).toBe('dark');
    await user.click(within(await openAccount(user)).getByRole('menuitem', { name: 'Switch to light mode' }));
    expect(document.documentElement.dataset.theme).toBe('light');
  });

  it('lists the languages with the current one checked, and switches', async () => {
    const change = vi.spyOn(i18n, 'changeLanguage').mockResolvedValue((() => '') as never);
    const user = userEvent.setup();
    renderShell();
    within(await openAccount(user))
      .getByRole('menuitem', { name: 'Change language' })
      .focus();
    await user.keyboard('{ArrowRight}');
    const menu = await screen.findByRole('menu', { name: 'Change language' });
    expect(
      within(menu)
        .getAllByRole('menuitemradio')
        .map((i) => i.textContent),
    ).toEqual(['English', 'Español', 'Deutsch', 'Français', 'Tiếng Việt']);
    expect(within(menu).getByRole('menuitemradio', { name: 'English' })).toHaveAttribute('aria-checked', 'true');
    await user.click(within(menu).getByRole('menuitemradio', { name: 'Deutsch' }));
    expect(change).toHaveBeenCalledWith('de');
    change.mockRestore();
  });
});

describe('adding', () => {
  it.each([
    ['Files or photos', '/intake?section=upload'],
    ['Person', '/people?new=1'],
    ['Organisation', '/organizations?new=1'],
    ['Source to sync', '/sources?section=connections&new=1'],
  ])('%s leads to where one is made', async (name, path) => {
    const user = userEvent.setup();
    renderShell();
    await user.click(screen.getByRole('button', { name: 'Add' }));
    await user.click(await screen.findByRole('menuitem', { name }));
    expect(location()).toHaveTextContent(path);
  });

  it('makes a group on the spot', async () => {
    const user = userEvent.setup();
    renderShell({ path: '/map' });
    await user.click(screen.getByRole('button', { name: 'Add' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Group' }));
    expect(await screen.findByRole('dialog', { name: 'New group' })).toBeInTheDocument();
    expect(screen.getByRole('status', { name: 'location', hidden: true })).toHaveTextContent('/map');
  });
});

describe('phone menu', () => {
  beforeEach(() => setMedia(NARROW));
  const open = async (user: ReturnType<typeof userEvent.setup>) => {
    await user.click(screen.getByRole('button', { name: 'Open menu' }));
    return within(await screen.findByRole('dialog', { name: 'Menu' }));
  };
  const gone = () => waitFor(() => expect(screen.queryByRole('dialog', { name: 'Menu' })).not.toBeInTheDocument());

  it('holds what is browsed by, the tools and the account', async () => {
    const user = userEvent.setup();
    renderShell();
    expect(screen.queryByRole('navigation', { name: 'Labels' })).not.toBeInTheDocument();
    const menu = await open(user);
    expect(menu.getByRole('navigation', { name: 'Labels' })).toBeInTheDocument();
    expect(menu.getByRole('navigation', { name: 'Groups' })).toBeInTheDocument();
    expect(menu.getByRole('button', { name: /^Account menu/ })).toBeInTheDocument();
    expect(
      within(menu.getByRole('navigation', { name: 'Tools' }))
        .getAllByRole('link')
        .map((l) => l.textContent),
    ).toEqual(['Intake', 'Sources', 'Settings']);
  });

  it('closes after following a link, and with its close button', async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click((await open(user)).getByRole('link', { name: 'Settings' }));
    expect(location()).toHaveTextContent('/settings');
    await gone();
    await user.click((await open(user)).getByRole('button', { name: 'Close menu' }));
    await gone();
  });
});

describe('user menu', () => {
  it('shows who is signed in and logs out', async () => {
    const user = userEvent.setup();
    const { auth } = renderShell({ path: '/documents' });
    await user.click(screen.getByRole('button', { name: /^Account menu/ }));
    const menu = await screen.findByRole('menu');
    expect(within(menu).getByText('ada')).toBeInTheDocument();
    expect(within(menu).getByText('ada@example.com')).toBeInTheDocument();
    await user.click(within(menu).getByRole('menuitem', { name: 'Log out' }));
    expect(auth.logout).toHaveBeenCalledTimes(1);
    expect(location()).toHaveTextContent('/login');
  });

  it('opens the tools, and the API docs in a new tab', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    const user = userEvent.setup();
    renderShell({ path: '/home' });
    await user.click(screen.getByRole('button', { name: /^Account menu/ }));
    await user.click(await screen.findByRole('menuitem', { name: 'API documentation' }));
    expect(open).toHaveBeenCalledWith('/swagger-ui', '_blank', 'noopener,noreferrer');

    await user.click(screen.getByRole('button', { name: /^Account menu/ }));
    await user.click(await screen.findByRole('menuitem', { name: 'Sources' }));
    expect(location()).toHaveTextContent('/sources');
    open.mockRestore();
  });
});
