import type { Page } from '@playwright/test';
import { test, expect } from './fixtures/auth';

/** Opens the account menu and returns the item that changes the theme. */
async function themeItem(page: Page, name: string) {
  await page.getByRole('button', { name: /^Account menu/ }).click();
  return page.getByRole('menuitem', { name });
}

/** Light/dark theme: the account menu and Settings → Appearance, persisted across reloads. */
test.describe('Theme', () => {
  test.use({ colorScheme: 'light' });

  test('the account menu switches the theme and it persists across a reload', async ({ dynamicUserPage: page }) => {
    await page.goto('/home');
    const html = page.locator('html');
    await expect(html).toHaveAttribute('data-theme', 'light');

    await (await themeItem(page, 'Switch to dark mode')).click();
    await expect(html).toHaveAttribute('data-theme', 'dark');

    await page.reload();
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await expect(html).toHaveAttribute('data-theme', 'dark');

    // And back
    await (await themeItem(page, 'Switch to light mode')).click();
    await expect(html).toHaveAttribute('data-theme', 'light');
    await page.reload();
    await expect(html).toHaveAttribute('data-theme', 'light');
  });

  test('the page and the navigation take the theme colours', async ({ dynamicUserPage: page }) => {
    await page.goto('/home');
    const nav = page.getByRole('navigation', { name: 'Main' });
    await expect(nav).toBeVisible();
    const colours = async () => ({
      body: await page.evaluate(() => getComputedStyle(document.body).backgroundColor),
      nav: await nav.evaluate((el) => getComputedStyle(el).backgroundColor),
      text: await page.evaluate(() => getComputedStyle(document.body).color),
    });
    const light = await colours();
    expect(light.body).toBe('rgb(241, 242, 244)');
    expect(light.nav).toBe('rgba(255, 255, 255, 0.86)');
    expect(light.text).toBe('rgb(18, 19, 22)');

    await (await themeItem(page, 'Switch to dark mode')).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    const dark = await colours();
    expect(dark.body).toBe('rgb(20, 20, 20)');
    expect(dark.nav).toBe('rgba(38, 38, 40, 0.86)');
    expect(dark.text).toBe('rgb(244, 244, 245)');
  });

  test('Settings → Appearance sets the theme', async ({ dynamicUserPage: page }) => {
    await page.goto('/settings/appearance');
    await expect(page.getByRole('heading', { level: 2, name: 'Appearance' })).toBeVisible();

    await page.getByRole('button', { name: 'Edit Theme' }).click();
    const theme = page.getByRole('radiogroup', { name: 'Theme' });
    await theme.getByText('Dark', { exact: true }).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect(theme.getByRole('radio', { name: /^Dark/ })).toBeChecked();

    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.getByRole('button', { name: 'Edit Theme' }).click();
    await expect(page.getByRole('radiogroup', { name: 'Theme' }).getByRole('radio', { name: /^Dark/ })).toBeChecked();
  });
});
