/**
 * Where the cards of a network stand. Whoever is in the middle is linked with everybody, so only
 * the links between the others say who belongs near whom; the lines to the middle are kept free of
 * other cards. The same input always gives the same picture.
 */

export interface Point {
  x: number;
  y: number;
}

/** Two cards, by their place in the list. */
export type Pair = readonly [number, number];

export interface PlaceOptions {
  /** Size of a card, with the room it keeps around it. */
  card: { width: number; height: number };
  /** Size of the card in the middle, at 0,0; none when nobody is in the middle. */
  centre?: { width: number; height: number };
  /** How much wider than high the picture should be. */
  stretch?: number;
  /** How wide the picture may be; cards that would stand further out go above or below others. */
  room?: number;
  /** Where cards stood before; they move as little as they can. */
  previous?: readonly (Point | undefined)[];
}

export interface Placed {
  points: Point[];
  /** Corner and size of the box around all cards and the middle one. */
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Steps apart beyond which it no longer matters how far. */
const FAR = 3;
/** Pixels for one step. */
const STEP = 120;
const ROUNDS = 30;
/** Pictures tried; the clearest is kept. */
const TRIES = 8;
const GOLDEN_ANGLE = 2.399963;

function randomFrom(seed: number) {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

/** How many steps each pair is apart, going through the cards themselves. */
function stepsApart(count: number, links: readonly Pair[]): number[][] {
  const known: number[][] = Array.from({ length: count }, () => []);
  for (const [a, b] of links) {
    known[a].push(b);
    known[b].push(a);
  }
  return known.map((_, from) => {
    const steps = new Array<number>(count).fill(FAR);
    steps[from] = 0;
    let edge = [from];
    for (let away = 1; away < FAR && edge.length > 0; away++) {
      const next: number[] = [];
      for (const here of edge)
        for (const there of known[here])
          if (there !== from && steps[there] === FAR) {
            steps[there] = away;
            next.push(there);
          }
      edge = next;
    }
    return steps;
  });
}

/** Moves pairs, in a shuffled order, towards the distance they should have; less each round. */
function settle(points: Point[], steps: number[][], random: () => number, previous: PlaceOptions['previous']) {
  const pairs: [number, number, number][] = [];
  for (let i = 0; i < points.length; i++) for (let j = i + 1; j < points.length; j++) pairs.push([i, j, steps[i][j] * STEP]);
  const first = (FAR * STEP) ** 2;
  const fall = Math.log(first / (0.1 * STEP * STEP)) / (ROUNDS - 1);
  const loose = (i: number) => (previous?.[i] ? 0.1 : 1);
  for (let round = previous ? Math.floor(ROUNDS * 0.6) : 0; round < ROUNDS; round++) {
    const eagerness = first * Math.exp(-fall * round);
    for (let k = pairs.length - 1; k > 0; k--) {
      const other = Math.floor(random() * (k + 1));
      [pairs[k], pairs[other]] = [pairs[other], pairs[k]];
    }
    for (const [i, j, wanted] of pairs) {
      const dx = points[i].x - points[j].x;
      const dy = points[i].y - points[j].y;
      const apart = Math.hypot(dx, dy) || 1e-6;
      const move = (Math.min(1, eagerness / (wanted * wanted)) * (apart - wanted)) / 2 / apart;
      points[i].x -= move * dx * loose(i);
      points[i].y -= move * dy * loose(i);
      points[j].x += move * dx * loose(j);
      points[j].y += move * dy * loose(j);
    }
  }
}

/** Moves the picture so that it goes as far to the left as to the right. */
function toMiddle(points: Point[]) {
  const across = points.map((p) => p.x);
  const middle = (Math.min(...across) + Math.max(...across)) / 2;
  for (const point of points) point.x -= middle;
}

/** How far from the middle a card may stand sideways. */
const reachOf = ({ card, centre, room = Infinity }: PlaceOptions) => Math.max(room / 2, (centre ? centre.width / 2 : 0) + card.width) - card.width / 2;

/** Pushes cards that lie over each other, or over the middle one, apart the shorter way that is free. */
function spread(points: Point[], options: PlaceOptions) {
  const { card, centre } = options;
  const reach = reachOf(options);
  const sideOf = (value: number) => (value < 0 ? -1 : 1);
  const isOut = (x: number) => Math.abs(x) > reach + 0.5;
  for (const point of points) point.x = Math.max(-reach, Math.min(reach, point.x));
  for (let round = 0; round < 400; round++) {
    let touched = false;
    for (let i = 0; i < points.length; i++) {
      const here = points[i];
      const fromMiddleX = centre ? (card.width + centre.width) / 2 - Math.abs(here.x) : 0;
      const fromMiddleY = centre ? (card.height + centre.height) / 2 - Math.abs(here.y) : 0;
      if (fromMiddleX > 0.5 && fromMiddleY > 0.5) {
        touched = true;
        if (fromMiddleX / card.width < fromMiddleY / card.height && !isOut(here.x + sideOf(here.x) * fromMiddleX)) here.x += sideOf(here.x) * fromMiddleX;
        else here.y += sideOf(here.y) * fromMiddleY;
      }
      for (let j = i + 1; j < points.length; j++) {
        const there = points[j];
        const overX = card.width - Math.abs(here.x - there.x);
        const overY = card.height - Math.abs(here.y - there.y);
        if (overX <= 0.5 || overY <= 0.5) continue;
        touched = true;
        const push = (sideOf(here.x - there.x) * overX) / 2;
        if (overX / card.width < overY / card.height && !isOut(here.x + push) && !isOut(there.x - push)) {
          here.x += push;
          there.x -= push;
        } else {
          const push = (sideOf(here.y - there.y) * overY) / 2;
          here.y += push;
          there.y -= push;
        }
      }
    }
    if (!touched) return;
  }
}

function cross(a: Point, b: Point, c: Point, d: Point): boolean {
  const turn = (p: Point, q: Point, r: Point) => (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
  return turn(a, b, c) * turn(a, b, d) < 0 && turn(c, d, a) * turn(c, d, b) < 0;
}

/** Whether a line runs behind a card that is not one of its ends; touching its edge does not count. */
function runsBehind(from: Point, to: Point, at: Point, card: PlaceOptions['card']): boolean {
  let enters = 0;
  let leaves = 1;
  const sides = [
    [from.x - at.x, to.x - from.x, card.width * 0.44],
    [from.y - at.y, to.y - from.y, card.height * 0.4],
  ];
  for (const [start, change, half] of sides) {
    if (change === 0) {
      if (Math.abs(start) >= half) return false;
      continue;
    }
    const [one, other] = [(-half - start) / change, (half - start) / change];
    enters = Math.max(enters, Math.min(one, other));
    leaves = Math.min(leaves, Math.max(one, other));
  }
  return enters < leaves;
}

const MIDDLE: Point = { x: 0, y: 0 };

/** Whether the line from the middle to a card runs behind another one. */
const isHidden = (points: readonly Point[], to: number, card: PlaceOptions['card']) =>
  points.some((at, other) => other !== to && runsBehind(MIDDLE, points[to], at, card));

/** Where a card could go instead, the nearest places first: around the middle, and further out. */
function placesNear(from: Point, stretch: number): Point[] {
  const angle = Math.atan2(from.y, from.x / stretch);
  const away = Math.hypot(from.x / stretch, from.y);
  const places: Point[] = [];
  for (const out of [1, 1.2, 1.45])
    for (let turn = -18; turn <= 18; turn++) {
      const to = angle + (turn * Math.PI) / 18;
      places.push({ x: away * out * Math.cos(to) * stretch, y: away * out * Math.sin(to) });
    }
  const far = (p: Point) => Math.hypot(p.x - from.x, p.y - from.y);
  return places.sort((a, b) => far(a) - far(b));
}

/** Moves a card whose line to the middle is hidden to where it can be seen, if there is such a place. */
function uncover(points: Point[], options: PlaceOptions) {
  const { card, centre, stretch = 1.4, previous } = options;
  if (!centre) return;
  const reach = reachOf(options);
  points.forEach((point, index) => {
    if (previous?.[index] || !isHidden(points, index, card)) return;
    const others = points.filter((_, i) => i !== index);
    const isFree = (at: Point) =>
      Math.abs(at.x) <= reach &&
      others.every((p) => Math.abs(p.x - at.x) >= card.width || Math.abs(p.y - at.y) >= card.height) &&
      (Math.abs(at.x) >= (card.width + centre.width) / 2 || Math.abs(at.y) >= (card.height + centre.height) / 2) &&
      others.every((p) => !runsBehind(MIDDLE, at, p, card) && !runsBehind(MIDDLE, p, at, card));
    points[index] = placesNear(point, stretch).find(isFree) ?? point;
  });
}

/** How hard a picture is to follow: lines crossing, and twice for lines hidden behind a card. */
export function tangle(points: readonly Point[], links: readonly Pair[], options: PlaceOptions): number {
  let count = 0;
  links.forEach(([a, b], index) => {
    for (const [c, d] of links.slice(index + 1)) {
      const apart = a !== c && a !== d && b !== c && b !== d;
      if (apart && cross(points[a], points[b], points[c], points[d])) count += 1;
    }
    points.forEach((at, card) => {
      if (card !== a && card !== b && runsBehind(points[a], points[b], at, options.card)) count += 2;
    });
    if (options.centre && runsBehind(points[a], points[b], MIDDLE, options.centre)) count += 2;
  });
  if (options.centre) count += points.filter((_, i) => isHidden(points, i, options.card)).length;
  return count;
}

export function place(count: number, links: readonly Pair[], options: PlaceOptions): Placed {
  const { card, centre, stretch = 1.4, previous } = options;
  const steps = stepsApart(count, links);
  let best: { points: Point[]; tangle: number } | undefined;
  for (let attempt = 0; attempt < TRIES && best?.tangle !== 0; attempt++) {
    const points = steps.map((_, i) => {
      const before = previous?.[i];
      if (before) return { x: before.x / stretch, y: before.y };
      const away = STEP * Math.sqrt(i + 0.5);
      return { x: away * Math.cos(i * GOLDEN_ANGLE), y: away * Math.sin(i * GOLDEN_ANGLE) };
    });
    settle(points, steps, randomFrom(attempt + 1), previous);
    for (const point of points) point.x *= stretch;
    if (!centre) toMiddle(points);
    spread(points, options);
    uncover(points, options);
    const measured = tangle(points, links, options);
    if (!best || measured < best.tangle) best = { points, tangle: measured };
  }
  const points = best?.points ?? [];
  const reach = (of: 'x' | 'y', size: 'width' | 'height', side: 1 | -1) =>
    Math.max(...points.map((p) => side * p[of] + card[size] / 2), centre ? centre[size] / 2 : -Infinity);
  if (points.length === 0 && !centre) return { points, left: 0, top: 0, width: 0, height: 0 };
  const left = -reach('x', 'width', -1);
  const top = -reach('y', 'height', -1);
  return { points, left, top, width: reach('x', 'width', 1) - left, height: reach('y', 'height', 1) - top };
}
