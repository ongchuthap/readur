import { describe, expect, it } from 'vitest';
import { documentTitle } from '../documentTitle';

describe('documentTitle', () => {
  it.each([
    ['Hóa đơn tiền điện 11-2026.pdf', 'Hóa đơn tiền điện 11-2026'],
    ['IMG_2041.HEIC', 'IMG_2041'],
    ['bao-cao.v2', 'bao-cao.v2'],
    ['Nghị định 13.2023', 'Nghị định 13.2023'],
    ['.pdf', '.pdf'],
    ['không có đuôi', 'không có đuôi'],
    ['a.tar.pdf', 'a.tar'],
  ])('%s is shown as %s', (name, shown) => expect(documentTitle(name)).toBe(shown));
});
