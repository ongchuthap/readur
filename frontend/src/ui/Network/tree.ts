import type { Placed, Point } from './place';

export interface Parentage {
  /** One or two. */
  parents: readonly string[];
  child: string;
}

export interface TreeOptions {
  card: { width: number; height: number };
  /** Between two who are not a couple. */
  gap: number;
  /** Between the two of a couple, where the line that joins them is seen. */
  coupleGap: number;
  /** Between the generations. */
  rowGap: number;
  /** Who of a couple stands left, and which child comes first: lower first. */
  rank?: (id: string) => number;
}

export interface PlacedTree extends Placed {
  /** The lines from parents to a child, for `d` of a path; as many as there are parentages. */
  branches: string[];
}

/** Those of a row who are married to each other, in the order they stand. */
type Unit = string[];

const SWEEPS = 6;
const ROUNDS = 40;

const mean = (values: number[]) => values.reduce((sum, v) => sum + v, 0) / values.length;

/** Joins couples of a row; whoever has two spouses stands between them. */
function unitsOf(row: readonly string[], couples: readonly (readonly [string, string])[], rank: (id: string) => number): Unit[] {
  const spouses = new Map<string, string[]>(row.map((id) => [id, []]));
  for (const [a, b] of couples) {
    if (a === b || !spouses.has(a) || !spouses.has(b)) continue;
    spouses.get(a)?.push(b);
    spouses.get(b)?.push(a);
  }
  const taken = new Set<string>();
  const walk = (from: string): Unit => {
    taken.add(from);
    const next = (spouses.get(from) ?? []).filter((id) => !taken.has(id));
    return [from, ...next.flatMap((id) => (taken.has(id) ? [] : walk(id)))];
  };
  // An end of a chain comes first, so that the one in the middle is found from there.
  const starts = [...row].sort((a, b) => (spouses.get(a)?.length ?? 0) - (spouses.get(b)?.length ?? 0) || rank(a) - rank(b));
  return starts.flatMap((id) => (taken.has(id) ? [] : [walk(id)]));
}

/** The nearest places to those wished for that keep the order and the distances. */
function settle(wished: number[], apart: number[]): number[] {
  // Distances taken out, what is left is to be in rising order: pool those that are not.
  let sum = 0;
  const shift = wished.map((_, i) => (sum += i === 0 ? 0 : apart[i - 1]));
  const pools: { total: number; count: number }[] = [];
  wished.forEach((wish, i) => {
    pools.push({ total: wish - shift[i], count: 1 });
    while (pools.length > 1) {
      const last = pools[pools.length - 1];
      const before = pools[pools.length - 2];
      if (before.total / before.count <= last.total / last.count) break;
      pools.splice(-2, 2, { total: before.total + last.total, count: before.count + last.count });
    }
  });
  return pools.flatMap(({ total, count }) => Array<number>(count).fill(total / count)).map((x, i) => x + shift[i]);
}

/**
 * Where a family stands: a row for each generation, couples side by side, children under both of
 * their parents. `ids` gives the order of the points returned.
 */
export function placeTree(
  ids: readonly string[],
  rows: readonly (readonly string[])[],
  couples: readonly (readonly [string, string])[],
  parentages: readonly Parentage[],
  { card, gap, coupleGap, rowGap, rank = () => 0 }: TreeOptions,
): PlacedTree {
  const parentsOf = new Map(parentages.map((p) => [p.child, p.parents]));
  const childrenOf = new Map<string, string[]>();
  for (const { parents, child } of parentages) {
    for (const parent of parents) childrenOf.set(parent, [...(childrenOf.get(parent) ?? []), child]);
  }
  const x = new Map<string, number>();
  const units = rows.map((row) => unitsOf([...row].sort((a, b) => rank(a) - rank(b)), couples, rank));
  const step = card.width + gap;
  const offsetIn = (unit: Unit, i: number) => (i - (unit.length - 1) / 2) * (card.width + coupleGap);
  const widthOf = (unit: Unit) => unit.length * card.width + (unit.length - 1) * coupleGap;
  const stand = (unit: Unit, middle: number) => unit.forEach((id, i) => x.set(id, middle + offsetIn(unit, i)));
  const lineUp = (row: Unit[]) => {
    let at = 0;
    for (const unit of row) {
      stand(unit, at + widthOf(unit) / 2);
      at += widthOf(unit) + gap;
    }
  };
  units.forEach(lineUp);

  const known = (list: readonly string[] | undefined) => (list ?? []).flatMap((id) => x.get(id) ?? []);
  const underParents = (id: string) => {
    const at = known(parentsOf.get(id));
    return at.length ? mean(at) : null;
  };
  const overChildren = (id: string) => {
    const at = known(childrenOf.get(id));
    return at.length ? mean(at) : null;
  };
  const wishOf = (unit: Unit, look: (id: string) => number | null) => {
    const wishes = unit.flatMap((id, i) => {
      const at = look(id);
      return at === null ? [] : [at - offsetIn(unit, i)];
    });
    return wishes.length ? mean(wishes) : null;
  };

  // Who stands beside whom: under the parents going down, over the children going up.
  const order = (row: Unit[], look: (id: string) => number | null) => {
    for (const unit of row) {
      const sides = unit.map(look);
      const [first, last] = [sides[0], sides[sides.length - 1]];
      const turn = first !== null && last !== null && Math.abs(first - last) > 1 ? first > last : unit.length === 2 && rank(unit[0]) > rank(unit[1]);
      if (turn) unit.reverse();
    }
    const now = new Map(row.map((unit) => [unit, wishOf(unit, look) ?? mean(unit.map((id) => x.get(id) ?? 0))]));
    row.sort((a, b) => (now.get(a) as number) - (now.get(b) as number) || Math.min(...a.map(rank)) - Math.min(...b.map(rank)));
    lineUp(row);
  };
  for (let sweep = 0; sweep < SWEEPS; sweep += 1) {
    if (sweep % 2 === 0) for (const row of [...units].reverse().slice(1)) order(row, overChildren);
    else for (const row of units.slice(1)) order(row, underParents);
  }

  for (let round = 0; round < ROUNDS; round += 1) {
    const all = round % 2 ? units : [...units].reverse();
    for (const row of all) {
      const wished = row.map((unit) => {
        const wishes = [wishOf(unit, underParents), wishOf(unit, overChildren)].filter((w) => w !== null);
        return wishes.length ? mean(wishes) : mean(unit.map((id) => x.get(id) ?? 0));
      });
      const apart = row.slice(1).map((unit, i) => (widthOf(row[i]) + widthOf(unit)) / 2 + step - card.width);
      settle(wished, apart).forEach((middle, i) => stand(row[i], middle));
    }
  }

  const y = new Map(rows.flatMap((row, r) => row.map((id) => [id, r * (card.height + rowGap)] as const)));
  const at = (id: string): Point => ({ x: x.get(id) ?? 0, y: y.get(id) ?? 0 });
  const points = ids.map(at);
  if (points.length === 0) return { points, left: 0, top: 0, width: 0, height: 0, branches: [] };
  const left = Math.min(...points.map((p) => p.x)) - card.width / 2;
  const top = Math.min(...points.map((p) => p.y)) - card.height / 2;
  return {
    points,
    left,
    top,
    width: Math.max(...points.map((p) => p.x)) + card.width / 2 - left,
    height: Math.max(...points.map((p) => p.y)) + card.height / 2 - top,
    branches: branches(parentages, at, card, rowGap),
  };
}

/** Down from the parents, along, and down to the child; families whose lines would run into each other go along at different heights. */
function branches(parentages: readonly Parentage[], at: (id: string) => Point, card: { width: number; height: number }, rowGap: number): string[] {
  const families = new Map<string, { from: number; to: number; row: number; level: number }>();
  const keyOf = (p: Parentage) => [...p.parents].sort().join(' ');
  for (const p of parentages) {
    const middle = mean(p.parents.map((id) => at(id).x));
    const child = at(p.child).x;
    const family = families.get(keyOf(p)) ?? { from: middle, to: middle, row: at(p.parents[0]).y, level: 0 };
    families.set(keyOf(p), { ...family, from: Math.min(family.from, child), to: Math.max(family.to, child) });
  }
  const placed: { from: number; to: number; row: number; level: number }[] = [];
  for (const family of [...families.values()].sort((a, b) => a.from - b.from)) {
    const near = placed.filter((o) => o.row === family.row && o.to > family.from - 8 && o.from < family.to + 8);
    while (near.some((o) => o.level === family.level)) family.level += 1;
    placed.push(family);
  }
  return parentages.map((p) => {
    const family = families.get(keyOf(p));
    const child = at(p.child);
    const parent = at(p.parents[0]);
    const start = { x: mean(p.parents.map((id) => at(id).x)), y: p.parents.length > 1 ? parent.y : parent.y + card.height / 2 };
    const along = parent.y + card.height / 2 + rowGap / 2 + (family ? (family.level % 4) * 7 - 7 : 0);
    return `M${start.x} ${start.y}V${along}H${child.x}V${child.y - card.height / 2}`;
  });
}
