import { topSnippets } from '../search/ResultList';

const passage = (text: string, start: number, ranges: [number, number][]) => ({
  text,
  start_offset: start,
  end_offset: start + text.length,
  highlight_ranges: ranges.map(([from, to]) => ({ start: from, end: to })),
});

describe('topSnippets', () => {
  test('a passage found once for each word is shown once, with every word marked in order', () => {
    const text = 'Hợp đồng thuê nhà số 12';
    const shown = topSnippets([passage(text, 40, [[10, 14]]), passage(text, 40, [[0, 3]]), passage(text, 40, [[10, 14]])]);
    expect(shown).toEqual([passage(text, 40, [[0, 3], [10, 14]])]);
  });

  test('of passages that overlap, the one with more words marked is kept', () => {
    const wide = passage('tiền thuê nhà tháng 5', 100, [[0, 4], [5, 9]]);
    const narrow = passage('nhà tháng 5', 110, [[0, 3]]);
    expect(topSnippets([narrow, wide])).toEqual([wide]);
  });

  test('stands in the order of the text, and stops at the limit', () => {
    const late = passage('đoạn sau', 900, [[0, 4], [5, 8]]);
    const early = passage('đoạn đầu', 10, [[0, 4]]);
    const middle = passage('đoạn giữa', 400, []);
    expect(topSnippets([late, middle, early], 2)).toEqual([early, late]);
  });

  test('nothing found is nothing shown', () => {
    expect(topSnippets(undefined)).toEqual([]);
    expect(topSnippets([])).toEqual([]);
  });
});
