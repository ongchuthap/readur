import { useEffect, useMemo, useRef } from 'react';
import { place, type Pair, type Placed, type Point } from './place';
import { Sheet, SMALLEST, useWidth, type LineLook, type NetworkNode, type SheetSizes } from './Sheet';

export interface NetworkLine {
  a: string;
  b: string;
  look: Extract<LineLook, 'stated' | 'proposed' | 'together'>;
  /** How much there is behind a line of `together`. */
  weight?: 1 | 2 | 3;
}

export interface NetworkProps {
  /** Names the picture. */
  label: string;
  /** In the order they matter; the keyboard and a reader follow it. */
  nodes: readonly NetworkNode[];
  lines: readonly NetworkLine[];
  /** Whom the picture is about, always at its centre. */
  middle?: Pick<NetworkNode, 'id' | 'mark' | 'name' | 'line'>;
  selectedId?: string | null;
  onSelect: (id: string | null) => void;
  /** What each kind of line means. Only those drawn are explained. */
  legend: Partial<Record<LineLook, string>>;
}

type Sizes = SheetSizes & { stretch: number };

const WIDE: Sizes = { card: { width: 204, height: 60 }, centre: { width: 220, height: 68 }, gap: 28, stretch: 1.45 };
const NARROW: Sizes = { card: { width: 108, height: 104 }, centre: { width: 116, height: 108 }, gap: 8, stretch: 0.62 };
export const NARROW_BELOW = 620;

/** In less than this a picture that has to fit is harder to follow than one that scrolls. */
const FITS_FROM = 760;

/** How wide the picture may be to be seen whole; in steps, so that not every pixel moves the cards. */
const roomIn = (width: number) => (width >= NARROW_BELOW ? Math.max(FITS_FROM, width - (width % 40)) / SMALLEST : undefined);

const roomy = (size: { width: number; height: number }, gap: number) => ({ width: size.width + gap, height: size.height + gap });

/** Places the cards; those already there stay near where they were, also around somebody else. */
function usePlaces(nodes: readonly NetworkNode[], lines: readonly NetworkLine[], middleId: string | undefined, sizes: Sizes, room: number | undefined): Placed {
  const before = useRef<{ sizes: Sizes; middleId?: string; at: Map<string, Point> } | null>(null);
  const key = JSON.stringify([middleId, nodes.map((n) => n.id), lines.map((l) => [l.a, l.b])]);
  const placed = useMemo(() => {
    const index = new Map(nodes.map((n, i) => [n.id, i]));
    const pairs = lines.flatMap((l): Pair[] => {
      const [a, b] = [index.get(l.a), index.get(l.b)];
      return a === undefined || b === undefined || a === b ? [] : [[a, b]];
    });
    const old = before.current?.sizes === sizes ? before.current : null;
    const moved = (middleId && old?.middleId !== middleId && old?.at.get(middleId)) || { x: 0, y: 0 };
    const previous = nodes.map((n) => {
      const at = old?.at.get(n.id);
      return at && { x: at.x - moved.x, y: at.y - moved.y };
    });
    return place(nodes.length, pairs, {
      card: roomy(sizes.card, sizes.gap),
      centre: middleId ? roomy(sizes.centre, sizes.gap) : undefined,
      stretch: sizes.stretch,
      room,
      previous: previous.some(Boolean) ? previous : undefined,
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, sizes, room]);
  useEffect(() => {
    before.current = { sizes, middleId, at: new Map(nodes.map((n, i) => [n.id, placed.points[i]])) };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [placed]);
  return placed;
}

/** Who knows whom, as cards joined by lines. */
export function Network({ nodes, lines, middle, selectedId = null, ...rest }: NetworkProps) {
  const [box, width] = useWidth();
  const isNarrow = width > 0 && width < NARROW_BELOW;
  const sizes = isNarrow ? NARROW : WIDE;
  const placed = usePlaces(nodes, lines, middle?.id, sizes, roomIn(width));
  const at = new Map(nodes.map((n, i) => [n.id, placed.points[i]]));
  if (middle) at.set(middle.id, { x: 0, y: 0 });
  const drawn = lines.flatMap((l) => {
    const [a, b] = [at.get(l.a), at.get(l.b)];
    return a && b ? [{ key: `${l.a} ${l.b}`, path: `M${a.x} ${a.y}L${b.x} ${b.y}`, look: l.look, weight: l.weight, ends: [l.a, l.b] }] : [];
  });
  return <Sheet {...rest} {...{ nodes, middle, selectedId, sizes, isNarrow, width, placed }} lines={drawn} boxRef={box} />;
}
