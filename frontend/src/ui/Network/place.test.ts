import { place, tangle, type Pair, type PlaceOptions, type Point } from './place';

const options: PlaceOptions = { card: { width: 176, height: 72 }, centre: { width: 220, height: 84 } };

/** A small world: families of four who all know each other, and a few who know one of the next. */
function families(count: number): Pair[] {
  const links: Pair[] = [];
  for (let i = 0; i < count; i++) {
    for (let j = i + 1; j < count && Math.floor(j / 4) === Math.floor(i / 4); j++) links.push([i, j]);
    if (i % 4 === 0 && i + 4 < count) links.push([i, i + 4]);
  }
  return links;
}

const overlaps = (points: Point[]) =>
  points.flatMap((a, i) =>
    points.slice(i + 1).filter((b) => Math.abs(a.x - b.x) < options.card.width - 1 && Math.abs(a.y - b.y) < options.card.height - 1),
  );

describe('placing the cards around somebody', () => {
  it('gives the same picture for the same people', () => {
    expect(place(24, families(24), options)).toEqual(place(24, families(24), options));
  });

  it.each([1, 3, 12, 24, 40])('lays no card over another or over the middle one, with %i of them', (count) => {
    const { points } = place(count, families(count), options);
    expect(points).toHaveLength(count);
    expect(overlaps(points)).toEqual([]);
    const middle = points.filter((p) => Math.abs(p.x) < (176 + 220) / 2 - 1 && Math.abs(p.y) < (72 + 84) / 2 - 1);
    expect(middle).toEqual([]);
  });

  it.each([6, 9, 12])('shows the line from the middle to nearly each of %i', (count) => {
    const { points } = place(count, families(count), options);
    const hidden = points.filter((to, i) =>
      points.some((at, j) => {
        if (i === j) return false;
        return [0.2, 0.4, 0.6, 0.8].some((along) => Math.abs(to.x * along - at.x) < 60 && Math.abs(to.y * along - at.y) < 24);
      }),
    );
    expect(hidden.length).toBeLessThanOrEqual(count / 12);
  });

  it('keeps every card inside the box it reports', () => {
    const placed = place(24, families(24), options);
    for (const { x, y } of placed.points) {
      expect(x - options.card.width / 2).toBeGreaterThanOrEqual(placed.left - 0.01);
      expect(y - options.card.height / 2).toBeGreaterThanOrEqual(placed.top - 0.01);
      expect(x + options.card.width / 2).toBeLessThanOrEqual(placed.left + placed.width + 0.01);
      expect(y + options.card.height / 2).toBeLessThanOrEqual(placed.top + placed.height + 0.01);
    }
  });

  it('puts those who know each other nearer than those who do not', () => {
    const links: Pair[] = [[0, 1], [2, 3]];
    const { points } = place(4, links, options);
    const apart = (a: number, b: number) => Math.hypot((points[a].x - points[b].x) / 1.4, points[a].y - points[b].y);
    expect(Math.max(apart(0, 1), apart(2, 3))).toBeLessThan(Math.min(apart(0, 2), apart(0, 3), apart(1, 2), apart(1, 3)));
  });

  it('leaves few lines to untangle in a full picture', () => {
    const links = families(24);
    expect(tangle(place(24, links, options).points, links, { ...options, centre: undefined })).toBeLessThan(links.length / 2);
  });

  it('moves those already there only a little when more come', () => {
    const before = place(12, families(12), options);
    const after = place(20, families(20), { ...options, previous: before.points });
    const again = place(20, families(20), options);
    const moved = (to: Point[]) => before.points.reduce((sum, p, i) => sum + Math.hypot(p.x - to[i].x, p.y - to[i].y), 0) / 12;
    expect(moved(after.points)).toBeLessThan(90);
    expect(moved(after.points)).toBeLessThan(moved(again.points) / 2);
  });

  it('uses the middle too when nobody stands there', () => {
    const { points, width, height } = place(1, [], { card: options.card });
    expect({ width, height }).toEqual(options.card);
    expect(points).toHaveLength(1);
    expect(place(0, [], { card: options.card })).toEqual({ points: [], left: 0, top: 0, width: 0, height: 0 });
  });

  it('stays within the room there is, with or without somebody in the middle', () => {
    const links = families(24);
    for (const centre of [options.centre, undefined]) {
      const free = place(24, links, { ...options, centre });
      const { points, width } = place(24, links, { ...options, centre, room: 760 });
      expect(free.width).toBeGreaterThan(760);
      expect(width).toBeLessThanOrEqual(761);
      expect(overlaps(points)).toEqual([]);
    }
  });

  it('leaves a picture alone that has room enough', () => {
    const free = place(12, families(12), options);
    expect(place(12, families(12), { ...options, room: 4000 })).toEqual(free);
  });

  it('has room for the middle one alone', () => {
    expect(place(0, [], options)).toEqual({ points: [], left: -110, top: -42, width: 220, height: 84 });
  });
});
