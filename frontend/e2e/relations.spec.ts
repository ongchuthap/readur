import { test, expect } from './fixtures/auth';
import { TestHelpers } from './utils/test-helpers';

const MARRIAGE = `GIẤY CHỨNG NHẬN KẾT HÔN
Số: 45/2012
Họ và tên vợ: Trần Thị Bích
Ngày sinh: 12/3/1985
Họ và tên chồng: Nguyễn Văn An
Ngày sinh: 05/11/1983
Ngày 02 tháng 9 năm 2012`;
const CONTRACT = `HỢP ĐỒNG LAO ĐỘNG
Số: 12/2019/HĐLĐ
Ngày 04 tháng 5 năm 2019
BÊN A: CÔNG TY CỔ PHẦN HOÀ PHÁT LONG
Đại diện: Ông Vũ Đức Long, chức vụ: Giám đốc
BÊN B: Ông Nguyễn Văn An
Ngày sinh: 05/11/1983`;

// Two papers, nothing else: who is in them becomes a diagram, and links in what is written.
test.describe('Relations', () => {
  test('names in documents become links, records and a diagram', async ({ dynamicUserPage: page }) => {
    test.setTimeout(120000);
    const helpers = new TestHelpers(page);
    const paper = (name: string, text: string) => helpers.uploadBufferViaAPI(name, Buffer.from(text), 'text/plain');
    const marriage = await paper('ket-hon.txt', MARRIAGE);
    const contract = await paper('hop-dong.txt', CONTRACT);

    // Nobody typed a name yet.
    const everybody = page.getByRole('list', { name: 'People and organisations' });
    await expect(async () => {
      await page.goto('/relations');
      await expect(everybody.getByRole('button', { name: /^Nguyễn Văn An/ })).toBeVisible({ timeout: 2000 });
      await expect(everybody.getByRole('button', { name: /^Công ty Cổ phần Hoà Phát Long/ })).toBeVisible({ timeout: 2000 });
    }).toPass({ timeout: 60000 });

    // One answer makes a record, with both papers.
    await everybody.getByRole('button', { name: /^Nguyễn Văn An/ }).click();
    await page.getByRole('button', { name: 'Put in the middle' }).click();
    await page.getByRole('button', { name: 'New record' }).click();
    await page.getByRole('link', { name: 'Open record' }).first().click();
    const record = page.getByRole('dialog', { name: 'Nguyễn Văn An' });
    await expect(record.getByRole('tab', { name: 'Documents 2' })).toBeVisible();
    await page.keyboard.press('Escape');

    // The marriage is a suggestion with its words until it is confirmed.
    await page.getByRole('button', { name: /^Trần Thị Bích.*suggested/ }).first().click();
    const why = page.getByRole('region', { name: 'Trần Thị Bích' });
    await expect(why.getByRole('blockquote')).toContainText('Trần Thị Bích');
    await why.getByRole('button', { name: 'That is right' }).click();
    await expect(page.getByRole('button', { name: /^Trần Thị Bích/ }).first()).not.toHaveAccessibleName(/suggested/);

    // In the text the name leads to the record.
    await page.goto(`/documents?document=${contract}`);
    const text = page.getByRole('region', { name: 'Extracted text' });
    await expect(text.getByRole('link', { name: 'Nguyễn Văn An' })).toHaveAttribute('href', /^\/people\?party=/);

    // So it does in a comment, and the record lists the comment.
    await page.goto(`/documents?document=${marriage}`);
    await page.getByRole('tab', { name: 'Comments' }).click();
    await page.getByRole('textbox', { name: /comment/i }).fill('Hỏi [[Nguyễn Văn An]] về bản sao');
    await page.getByRole('button', { name: 'Post' }).click();
    await page.getByRole('article').getByRole('link', { name: 'Nguyễn Văn An' }).click();
    await record.getByRole('tab', { name: 'Relations' }).click();
    await expect(record.getByRole('region', { name: 'Named in' })).toContainText('in a comment');
    await expect(record.getByRole('link', { name: 'Trần Thị Bích' }).first()).toBeVisible();
  });

  test('can be switched off', async ({ dynamicUserPage: page }) => {
    await page.goto('/contacts/review');
    const linking = page.getByRole('switch', { name: /Find people and organisations in documents/ });
    await expect(linking).toBeChecked();
    await page.getByText('Find people and organisations in documents').click();
    await expect(linking).not.toBeChecked();
    await page.reload();
    await expect(linking).not.toBeChecked();
  });
});
