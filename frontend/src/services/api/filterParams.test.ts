import { expect, test } from 'vitest';
import { serializeFilterParams } from './filterParams';

test('names are joined with a bar, since they contain commas, and ids with a comma', () => {
  expect(
    serializeFilterParams({
      label_ids: ['a', 'b'],
      correspondents: ['Bộ Văn hóa, Thể thao và Du lịch', 'EVN'],
      signers: [],
      document_number: undefined,
    }),
  ).toEqual({ label_ids: 'a,b', correspondents: 'Bộ Văn hóa, Thể thao và Du lịch|EVN' });
});
