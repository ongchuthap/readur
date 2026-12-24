import { test, expect } from './fixtures/auth';

// One person's phone number and the accounts it opens, from an empty library.
test.describe('Online accounts', () => {
  test('recognises a pasted link, keeps no password and says what a lost number takes with it', async ({ dynamicUserPage: page }) => {
    await page.goto('/people');
    await page.getByRole('button', { name: 'New person' }).first().click();
    const making = page.getByRole('dialog', { name: 'New person' });
    await making.getByRole('textbox', { name: 'Full name' }).fill('Trần Thị Mẫu');
    await making.getByRole('button', { name: 'Create' }).click();
    const record = page.getByRole('dialog', { name: 'Trần Thị Mẫu' });

    await record.getByRole('button', { name: 'Phone', exact: true }).click();
    const phone = page.getByRole('dialog', { name: 'Add information' });
    await phone.getByRole('textbox', { name: 'Value' }).fill('0900 000 001');
    await phone.getByRole('button', { name: 'Save' }).click();
    await expect(record.getByText('0900 000 001')).toBeVisible();

    await record.getByRole('tab', { name: 'Accounts' }).click();
    await record.getByRole('button', { name: 'Add account' }).click();
    const adding = page.getByRole('dialog', { name: 'Add account' });
    const find = adding.getByRole('searchbox');

    await find.fill('https://www.facebook.com/mau.tran.demo');
    await adding.getByRole('button', { name: /Facebook.*mau\.tran\.demo/ }).click();
    await adding.getByRole('group', { name: '0900 000 001' }).getByText('Sign in').click();
    await adding.getByRole('button', { name: 'Save and add another' }).click();

    await find.fill('vietcom');
    await adding.getByRole('button', { name: 'Vietcombank' }).click();
    const number = adding.getByRole('textbox', { name: 'Account number' });
    await number.fill('mật khẩu: Abc@12345');
    await adding.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(adding.getByText(/Readur does not store those/)).toBeVisible();
    await number.fill('0011000123456');
    await adding.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(adding).toBeHidden();

    await expect(record.getByRole('link', { name: 'mau.tran.demo' })).toHaveAttribute('href', 'https://www.facebook.com/mau.tran.demo');
    await expect(record.getByText('0011000123456')).toHaveCount(0);
    await record.getByRole('button', { name: 'Show secret values' }).click();
    await expect(record.getByText('0011000123456')).toBeVisible();
    await expect(record.getByRole('region', { name: 'If this number or email is lost' })).toContainText('Facebook');
  });
});
