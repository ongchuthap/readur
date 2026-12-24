import { describe, expect, it } from 'vitest';
import { tilesInRows } from '../shelf';

const space = { width: 1000, height: 200, gap: 20 };

describe('tilesInRows', () => {
  it('fills whole rows and leaves the tile that would start another', () => {
    // 300 wide each: three to a row (940), the fourth starts the next one.
    const ratios = Array.from({ length: 10 }, () => 1.5);
    expect(tilesInRows(ratios, space, 1)).toBe(3);
    expect(tilesInRows(ratios, space, 2)).toBe(6);
  });

  it('counts the gaps', () => {
    expect(tilesInRows([2.5, 2.5], space, 1)).toBe(1);
    expect(tilesInRows([2.4, 2.5], space, 1)).toBe(2);
  });

  it('shows all when they fit, and one that is wider than the shelf', () => {
    expect(tilesInRows([1, 1], space, 1)).toBe(2);
    expect(tilesInRows([], space, 1)).toBe(0);
    expect(tilesInRows([9, 1], space, 1)).toBe(1);
  });
});
