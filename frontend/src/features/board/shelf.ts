import { useLayoutEffect, useRef, useState, type RefObject } from 'react';

export interface ShelfSpace {
  width: number;
  height: number;
  gap: number;
}

/** How many tiles of these shapes fill `rows` whole rows, breaking lines the way a flex row does. */
export function tilesInRows(ratios: readonly number[], { width, height, gap }: ShelfSpace, rows: number): number {
  let used = 0;
  let row = 1;
  for (let i = 0; i < ratios.length; i += 1) {
    const tile = ratios[i] * height;
    if (used > 0 && used + gap + tile > width) {
      row += 1;
      used = 0;
      if (row > rows) return i;
    }
    used += (used > 0 ? gap : 0) + tile;
  }
  return ratios.length;
}

/** Rows shown: one lies above the panels on a wide screen; a phone has room for few tiles in each. */
const rowsFor = (width: number) => (width >= 1100 ? 1 : width >= 700 ? 2 : 3);

/** Measures the shelf and says how many tiles to show. All of them where nothing can be measured. */
export function useShelf(ratios: readonly number[]): { ref: RefObject<HTMLUListElement | null>; shown: number } {
  const ref = useRef<HTMLUListElement>(null);
  const [space, setSpace] = useState<ShelfSpace | null>(null);
  const isEmpty = ratios.length === 0;

  useLayoutEffect(() => {
    const shelf = ref.current;
    if (!shelf) return undefined;
    const measure = () => {
      const style = getComputedStyle(shelf);
      const height = Number.parseFloat(style.getPropertyValue('--shelf-height'));
      const gap = Number.parseFloat(style.columnGap);
      if (shelf.clientWidth > 0 && height > 0) setSpace({ width: shelf.clientWidth, height, gap: gap || 0 });
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(shelf);
    return () => observer.disconnect();
  }, [isEmpty]);

  return { ref, shown: space ? tilesInRows(ratios, space, rowsFor(space.width)) : ratios.length };
}
