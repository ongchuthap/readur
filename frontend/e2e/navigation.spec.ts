import { test, expect } from './fixtures/auth';

/** The five places in the bar, and the tools behind the account's avatar. `heading: null` means the page names itself. */
const DESTINATIONS: { name: string; path: string; heading: string | null }[] = [
  { name: 'Home', path: '/home', heading: null },
  { name: 'Documents', path: '/documents', heading: 'Documents' },
  { name: 'Photos', path: '/photos', heading: 'Photos' },
  { name: 'Contacts', path: '/people', heading: 'Contacts' },
  { name: 'Map', path: '/map', heading: 'Map' },
];
const TOOLS: { name: string; path: string; heading: string | null }[] = [
  { name: 'Intake', path: '/intake', heading: 'Intake' },
  { name: 'Sources', path: '/sources', heading: 'Sources' },
  { name: 'Settings', path: '/settings', heading: 'Settings' },
];

const title = (page: import('@playwright/test').Page, heading: string | null) =>
  heading ? page.getByRole('heading', { level: 1, name: heading }) : page.getByRole('heading', { level: 1 });

test.describe('Navigation', () => {
  test('should reach every destination after login', async ({ dynamicAdminPage: page }) => {
    for (const d of [...DESTINATIONS, ...TOOLS, { path: '/search', heading: null }]) {
      await page.goto(d.path);
      await expect(title(page, d.heading)).toBeVisible();
      // Exactly one page title per destination
      await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
    }

    // The upload section has a file input behind its "Choose files" button
    await page.goto('/intake?section=upload');
    await expect(page.locator('input[type="file"]')).toBeAttached();
    await expect(page.getByRole('button', { name: 'Choose files' }).first()).toBeVisible();
  });

  test('should navigate with the main navigation and mark the current page', async ({ dynamicAdminPage: page }) => {
    await page.goto('/home');
    const nav = page.getByRole('navigation', { name: 'Main' });
    await expect(nav.getByRole('link')).toHaveCount(DESTINATIONS.length);

    for (const d of DESTINATIONS) {
      await nav.getByRole('link', { name: d.name }).click();
      await expect(page).toHaveURL(new RegExp(`${d.path}(\\?|$|/)`));
      await expect(title(page, d.heading)).toBeVisible();
      await expect(nav.getByRole('link', { name: d.name })).toHaveAttribute('aria-current', 'page');
    }

    // The wordmark goes home
    await page.getByRole('link', { name: 'Readur home' }).click();
    await expect(page).toHaveURL(/\/home$/);
  });

  test('the account menu leads to the tools', async ({ dynamicAdminPage: page }) => {
    await page.goto('/home');
    for (const d of TOOLS) {
      await page.getByRole('button', { name: /^Account menu/ }).click();
      await page.getByRole('menuitem', { name: d.name, exact: true }).click();
      await expect(page).toHaveURL(new RegExp(`${d.path}(\\?|$|/)`));
      await expect(title(page, d.heading)).toBeVisible();
    }
  });

  test('the Add menu starts each new thing where it belongs', async ({ dynamicAdminPage: page }) => {
    await page.goto('/home');
    const add = async (name: string) => {
      await page.getByRole('banner').getByRole('button', { name: 'Add', exact: true }).click();
      await page.getByRole('menuitem', { name, exact: true }).click();
    };
    await add('Files or photos');
    await expect(page).toHaveURL(/\/intake\?section=upload/);
    await add('Source to sync');
    await expect(page.getByRole('dialog', { name: 'Add connection' })).toBeVisible();
    await page.keyboard.press('Escape');
    await add('Person');
    await expect(page).toHaveURL(/\/people/);
    await expect(page.getByRole('dialog')).toBeVisible();
  });

  test('Documents lists groups and labels beside it and links into them', async ({ dynamicAdminPage: page }) => {
    await page.goto('/documents');
    await expect(page.getByRole('navigation', { name: 'Groups' })).toBeVisible();
    const labels = page.getByRole('navigation', { name: 'Labels' });
    await labels.getByRole('link', { name: 'All labels' }).click();
    await expect(page).toHaveURL(/\/settings\/labels$/);
  });

  test('should offer a skip link to the main content', async ({ dynamicAdminPage: page }) => {
    await page.goto('/home');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    const skip = page.getByRole('link', { name: 'Skip to content' });
    await expect(skip).toHaveAttribute('href', '#main');
    await skip.focus();
    await expect(skip).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('main')).toBeFocused();
  });

  test('should send unknown paths home', async ({ dynamicAdminPage: page }) => {
    await page.goto('/no-such-page');
    await expect(page).toHaveURL(/\/home$/);
  });
});
