import { describe, expect, it } from 'vitest';
import { placeTree, type Parentage } from './tree';

const options = { card: { width: 100, height: 60 }, gap: 20, coupleGap: 30, rowGap: 60 };

/** Three generations around "me": both pairs of grandparents, a sister, a wife and two children. */
const rows = [
  ['mothers-mother', 'fathers-father', 'mothers-father', 'fathers-mother'],
  ['mother', 'father'],
  ['wife', 'sister', 'me'],
  ['second', 'first'],
];
const couples: [string, string][] = [
  ['fathers-father', 'fathers-mother'],
  ['mothers-father', 'mothers-mother'],
  ['mother', 'father'],
  ['me', 'wife'],
];
const parentages: Parentage[] = [
  { parents: ['fathers-father', 'fathers-mother'], child: 'father' },
  { parents: ['mothers-father', 'mothers-mother'], child: 'mother' },
  { parents: ['father', 'mother'], child: 'me' },
  { parents: ['father', 'mother'], child: 'sister' },
  { parents: ['me', 'wife'], child: 'first' },
  { parents: ['me', 'wife'], child: 'second' },
];
const ids = rows.flat();
const women = ['mothers-mother', 'fathers-mother', 'mother', 'wife', 'sister'];
const rank = (id: string) => (id === 'second' ? 2 : id === 'first' ? 1 : women.includes(id) ? 1 : 0);

const where = (all = placeTree(ids, rows, couples, parentages, { ...options, rank })) => new Map(ids.map((id, i) => [id, all.points[i]]));

describe('placeTree', () => {
  it('gives every generation a row, parents above their children', () => {
    const at = where();
    for (const { parents, child } of parentages) {
      for (const parent of parents) expect(at.get(parent)!.y).toBeLessThan(at.get(child)!.y);
    }
    for (const row of rows) expect(new Set(row.map((id) => at.get(id)!.y)).size).toBe(1);
  });

  it('puts couples side by side and leaves room between everybody', () => {
    const at = where();
    for (const [a, b] of couples) expect(Math.abs(at.get(a)!.x - at.get(b)!.x)).toBeCloseTo(130);
    for (const row of rows) {
      const xs = row.map((id) => at.get(id)!.x).sort((a, b) => a - b);
      xs.slice(1).forEach((x, i) => expect(x - xs[i]).toBeGreaterThanOrEqual(119.9));
    }
  });

  it('keeps the side of the father left, the mother right, and children in order of birth', () => {
    const at = where();
    const x = (id: string) => at.get(id)!.x;
    expect(x('father')).toBeLessThan(x('mother'));
    expect(Math.max(x('fathers-father'), x('fathers-mother'))).toBeLessThan(Math.min(x('mothers-father'), x('mothers-mother')));
    expect(x('first')).toBeLessThan(x('second'));
  });

  it('centres children under their parents where nothing is in the way', () => {
    const at = where();
    const x = (id: string) => at.get(id)!.x;
    expect((x('first') + x('second')) / 2).toBeCloseTo((x('me') + x('wife')) / 2, 0);
  });

  it('stands whoever married twice between the two', () => {
    const list = ['one', 'both', 'two', 'a', 'b'];
    const placed = placeTree(
      list,
      [['one', 'two', 'both'], ['a', 'b']],
      [
        ['both', 'one'],
        ['both', 'two'],
      ],
      [
        { parents: ['both', 'one'], child: 'a' },
        { parents: ['both', 'two'], child: 'b' },
      ],
      options,
    );
    const x = (id: string) => placed.points[list.indexOf(id)].x;
    const [low, high] = [Math.min(x('one'), x('two')), Math.max(x('one'), x('two'))];
    expect(x('both')).toBeGreaterThan(low);
    expect(x('both')).toBeLessThan(high);
    // The child of the left couple is the left child: no line crosses.
    expect(x('a') < x('b')).toBe(x('one') < x('two'));
  });

  it('leads a line from the middle of the parents to each child', () => {
    const placed = placeTree(ids, rows, couples, parentages, { ...options, rank });
    const at = where(placed);
    placed.branches.forEach((line, i) => {
      const { parents, child } = parentages[i];
      const [, startX] = /^M(\S+) /.exec(line)!;
      expect(Number(startX)).toBeCloseTo((at.get(parents[0])!.x + at.get(parents[1])!.x) / 2);
      expect(line.endsWith(`H${at.get(child)!.x}V${at.get(child)!.y - 30}`)).toBe(true);
    });
  });

  it('is empty without anybody', () => {
    expect(placeTree([], [], [], [], options)).toEqual({ points: [], left: 0, top: 0, width: 0, height: 0, branches: [] });
  });
});
