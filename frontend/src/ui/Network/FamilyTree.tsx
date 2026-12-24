import { useMemo } from 'react';
import { NARROW_BELOW } from './Network';
import { Sheet, useWidth, type LineLook, type NetworkNode, type SheetSizes } from './Sheet';
import { placeTree, type Parentage } from './tree';

export interface Couple {
  a: string;
  b: string;
  look: Extract<LineLook, 'stated' | 'proposed' | 'ended'>;
}

export interface FamilyTreeProps {
  label: string;
  /** Oldest generation first. */
  rows: readonly (readonly NetworkNode[])[];
  couples: readonly Couple[];
  parentages: readonly (Parentage & { look: Extract<LineLook, 'child' | 'proposed'> })[];
  /** Who of a couple stands left, and which child comes first: lower first. */
  rank?: (id: string) => number;
  selectedId?: string | null;
  onSelect: (id: string | null) => void;
  legend: Partial<Record<LineLook, string>>;
}

type Sizes = SheetSizes & { coupleGap: number; rowGap: number };

const CENTRE = { width: 0, height: 0 };
const WIDE: Sizes = { card: { width: 196, height: 60 }, centre: CENTRE, gap: 24, coupleGap: 28, rowGap: 60 };
const NARROW: Sizes = { card: { width: 104, height: 104 }, centre: CENTRE, gap: 10, coupleGap: 14, rowGap: 44 };

/** A family: a row for each generation, couples side by side, children under their parents. */
export function FamilyTree({ rows, couples, parentages, rank, selectedId = null, ...rest }: FamilyTreeProps) {
  const [box, width] = useWidth();
  const isNarrow = width > 0 && width < NARROW_BELOW;
  const sizes = isNarrow ? NARROW : WIDE;
  const nodes = rows.flat();
  const key = JSON.stringify([rows.map((row) => row.map((n) => n.id)), couples.map((c) => [c.a, c.b]), parentages.map((p) => [p.parents, p.child])]);
  const placed = useMemo(
    () =>
      placeTree(
        nodes.map((n) => n.id),
        rows.map((row) => row.map((n) => n.id)),
        couples.map((c) => [c.a, c.b]),
        parentages,
        { ...sizes, rank },
      ),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [key, sizes],
  );
  const at = new Map(nodes.map((n, i) => [n.id, placed.points[i]]));
  const lines = [
    ...parentages.map((p, i) => ({ key: `${p.parents.join(' ')} ${p.child}`, path: placed.branches[i], look: p.look, ends: [...p.parents, p.child] })),
    ...couples.flatMap((c) => {
      const [a, b] = [at.get(c.a), at.get(c.b)];
      return a && b ? [{ key: `${c.a} ${c.b}`, path: `M${a.x} ${a.y}H${b.x}`, look: c.look, ends: [c.a, c.b] }] : [];
    }),
  ];
  return <Sheet {...rest} {...{ nodes, lines, selectedId, sizes, isNarrow, width, placed }} boxRef={box} />;
}
