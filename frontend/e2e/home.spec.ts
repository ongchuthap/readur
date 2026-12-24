import { test, expect } from './fixtures/auth';
import { TEST_FILES } from './utils/test-data';
import { TestHelpers } from './utils/test-helpers';

// Home: the newest papers and photos, then what to decide, what is coming up and who turns up a lot.
test.describe('Home', () => {
  test('names the day and shows every region', async ({ dynamicAdminPage: page }) => {
    await page.goto('/home');
    const today = new Intl.DateTimeFormat('en', { weekday: 'long' }).format(new Date());
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(new RegExp(`^${today},`));
    for (const name of ['Latest', 'For you to decide', 'Coming up', 'Often lately']) {
      await expect(page.getByRole('region', { name })).toBeVisible();
    }
  });

  test('puts the newest things above, and the three lists side by side under them', async ({ dynamicAdminPage: page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto('/home');
    const names = ['Latest', 'For you to decide', 'Coming up', 'Often lately'];
    const regions = names.map((name) => page.getByRole('region', { name }));
    for (const region of regions) await expect(region).toBeVisible();
    const [latest, decide, dates, often] = await Promise.all(regions.map((r) => r.boundingBox()));
    expect(decide!.y).toBeGreaterThan(latest!.y + latest!.height - 1);
    expect(dates!.x).toBeGreaterThan(decide!.x + decide!.width - 1);
    expect(often!.x).toBeGreaterThan(dates!.x + dates!.width - 1);
  });

  test('stacks the three lists on a phone', async ({ dynamicAdminPage: page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto('/home');
    const regions = ['For you to decide', 'Coming up', 'Often lately'].map((name) => page.getByRole('region', { name }));
    for (const region of regions) await expect(region).toBeVisible();
    const [decide, dates, often] = await Promise.all(regions.map((r) => r.boundingBox()));
    expect(dates!.y).toBeGreaterThan(decide!.y + decide!.height - 1);
    expect(often!.y).toBeGreaterThan(dates!.y + dates!.height - 1);
  });

  test('a library without documents offers the two ways to fill it', async ({ dynamicUserPage: page }) => {
    await page.goto('/home');
    const latest = page.getByRole('region', { name: 'Latest' });
    await expect(latest.getByRole('link', { name: 'Upload' })).toHaveAttribute('href', '/intake?section=upload');
    await latest.getByRole('link', { name: 'Connect a source' }).click();
    await expect(page.getByRole('dialog', { name: 'Add connection' })).toBeVisible();
    await expect(page).toHaveURL(/\/sources\?section=connections$/);
  });

  test('shows a new document first and opens it', async ({ dynamicUserPage: page }) => {
    const helpers = new TestHelpers(page);
    await helpers.uploadDocumentViaAPI(TEST_FILES.test2);

    await page.goto('/home');
    const latest = page.getByRole('region', { name: 'Latest' });
    const item = latest.getByRole('link', { name: /test2/ });
    await expect(item).toBeVisible({ timeout: 20000 });
    await expect(latest.getByRole('link', { name: 'All documents' })).toHaveAttribute('href', '/documents');

    // It opens in the document drawer over Home.
    await item.click();
    await expect(page).toHaveURL(/\/home\?document=[0-9a-f-]{36}/);
    await expect(page.getByRole('dialog', { name: 'test2.jpg' })).toBeVisible();
  });
});
