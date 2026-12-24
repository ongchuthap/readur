import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import { NodeCard } from './NodeCard';
import type { Placed, Point } from './place';
import styles from './Network.module.css';

export interface NetworkNode {
  id: string;
  mark?: ReactNode;
  name: string;
  /** What it is to the one in the middle. */
  line?: string;
  /** Everything the picture says about it, its links too. */
  label: string;
  isTentative?: boolean;
  /** The one the picture is about. */
  isMiddle?: boolean;
}

/**
 * `stated` is on record, `proposed` waits for a decision, `together` is only often seen together,
 * `ended` is on record and over, `child` leads from parents to a child.
 */
export type LineLook = 'stated' | 'proposed' | 'together' | 'ended' | 'child';

const LOOKS: readonly LineLook[] = ['stated', 'ended', 'child', 'proposed', 'together'];

/** Drawn as two lines side by side. */
const isDouble = (look: LineLook) => look === 'stated' || look === 'ended';

export interface DrawnLine {
  key: string;
  /** What `d` of a path takes. */
  path: string;
  look: LineLook;
  weight?: 1 | 2 | 3;
  /** Whom it links. */
  ends: readonly string[];
}

export interface SheetSizes {
  card: { width: number; height: number };
  centre: { width: number; height: number };
  gap: number;
}

export interface SheetProps {
  label: string;
  nodes: readonly NetworkNode[];
  placed: Placed;
  lines: readonly DrawnLine[];
  sizes: SheetSizes;
  isNarrow: boolean;
  /** At 0,0 and no button: the picture is already about them. */
  middle?: Pick<NetworkNode, 'id' | 'mark' | 'name' | 'line'>;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  legend: Partial<Record<LineLook, string>>;
  /** Width of the room there is; 0 while it is not known. */
  width: number;
  boxRef: React.RefObject<HTMLDivElement>;
}

/** Smaller than this the words can no longer be read; the picture scrolls instead. */
export const SMALLEST = 0.84;

const DIRECTIONS: Record<string, Point> = {
  ArrowRight: { x: 1, y: 0 },
  ArrowLeft: { x: -1, y: 0 },
  ArrowDown: { x: 0, y: 1 },
  ArrowUp: { x: 0, y: -1 },
};

/** The nearest card that way, one a little to the side only when none lies straight ahead. */
export function nearestTowards(points: readonly Point[], from: number, direction: Point): number | null {
  let best: number | null = null;
  let least = Infinity;
  points.forEach((to, index) => {
    const x = to.x - points[from].x;
    const y = to.y - points[from].y;
    const ahead = x * direction.x + y * direction.y;
    const aside = Math.abs(x * direction.y) + Math.abs(y * direction.x);
    if (index === from || ahead < 8 || aside > ahead * 2.5) return;
    const cost = ahead + aside * 2;
    if (cost < least) [best, least] = [index, cost];
  });
  return best;
}

/** Width of an element, followed as it changes. */
export function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return undefined;
    setWidth(box.clientWidth);
    if (typeof ResizeObserver !== 'function') return undefined;
    const observer = new ResizeObserver(() => setWidth(box.clientWidth));
    observer.observe(box);
    return () => observer.disconnect();
  }, []);
  return [ref, width] as const;
}

/**
 * Cards joined by lines. It is a list of buttons laid out as a picture, so it reads and works the
 * same without seeing it: Tab goes in, arrows go to the next card that way.
 */
export function Sheet({ label, nodes, placed, lines, sizes, isNarrow, middle, selectedId, onSelect, legend, width, boxRef }: SheetProps) {
  const cards = useRef(new Map<string, HTMLButtonElement>());
  const [current, setCurrent] = useState<string | null>(null);
  const entry = nodes.find((n) => n.id === (selectedId ?? current)) ?? nodes.find((n) => n.isMiddle) ?? nodes[0];
  const linked = new Set(selectedId ? lines.filter((l) => l.ends.includes(selectedId)).flatMap((l) => l.ends) : []);
  const scale = width > 0 ? Math.min(1, Math.max(SMALLEST, width / placed.width)) : 1;
  const explained = LOOKS.filter((look) => legend[look] && lines.some((l) => l.look === look));

  // A picture wider than its box starts at whom it is about.
  const middleAt = nodes.findIndex((n) => n.isMiddle);
  const middleX = middleAt < 0 ? 0 : placed.points[middleAt].x;
  useLayoutEffect(() => {
    const box = boxRef.current;
    if (box) box.scrollLeft = (middleX - placed.left) * scale - box.clientWidth / 2;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [middle?.id, nodes[middleAt]?.id, sizes, width]);

  const onKeyDown = (event: KeyboardEvent, index: number) => {
    if (event.key === 'Escape' && selectedId) {
      event.preventDefault();
      event.stopPropagation();
      onSelect(null);
      return;
    }
    const direction = DIRECTIONS[event.key];
    const next = direction
      ? nearestTowards(placed.points, index, direction)
      : event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? nodes.length - 1
          : null;
    if (next === null) return;
    event.preventDefault();
    cards.current.get(nodes[next].id)?.focus();
  };

  const stand = (point: Point, size: { width: number; height: number }): CSSProperties => ({
    width: size.width,
    height: size.height,
    translate: `${point.x - placed.left - size.width / 2}px ${point.y - placed.top - size.height / 2}px`,
  });

  return (
    <div className={styles.network} data-narrow={isNarrow || undefined}>
      <div ref={boxRef} className={styles.scroller}>
        <div className={styles.sheet} style={{ width: placed.width * scale, height: placed.height * scale }}>
          <div className={styles.scaled} style={{ width: placed.width, height: placed.height, scale: String(scale) }}>
            <svg className={styles.lines} width={placed.width} height={placed.height} aria-hidden="true">
              <g transform={`translate(${-placed.left} ${-placed.top})`}>
                {lines.map((l) => {
                  const isOn = selectedId !== null && l.ends.includes(selectedId);
                  return (
                    <g key={l.key} data-look={l.look} data-weight={l.weight ?? 1} data-off={(selectedId && !isOn) || undefined}>
                      <path d={l.path} />
                      {isDouble(l.look) ? <path d={l.path} className={styles.gap} /> : null}
                    </g>
                  );
                })}
              </g>
            </svg>
            <ul className={styles.cards} aria-label={label}>
              {middle ? (
                <li className={styles.place} style={stand({ x: 0, y: 0 }, sizes.centre)}>
                  <NodeCard mark={middle.mark} name={middle.name} line={middle.line} isMiddle />
                </li>
              ) : null}
              {nodes.map((node, index) => (
                <li key={node.id} className={styles.place} style={stand(placed.points[index], sizes.card)}>
                  <NodeCard
                    ref={(el) => {
                      if (el) cards.current.set(node.id, el);
                      else cards.current.delete(node.id);
                    }}
                    mark={node.mark}
                    name={node.name}
                    line={node.line}
                    label={node.label}
                    isTentative={node.isTentative}
                    isMiddle={node.isMiddle}
                    isSelected={node.id === selectedId}
                    isLinked={linked.has(node.id)}
                    onPress={() => onSelect(node.id === selectedId ? null : node.id)}
                    tabIndex={node === entry ? 0 : -1}
                    onFocus={() => setCurrent(node.id)}
                    onKeyDown={(event) => onKeyDown(event, index)}
                  />
                </li>
              ))}
            </ul>
          </div>
        </div>
      </div>
      {explained.length > 0 ? (
        <ul className={styles.legend}>
          {explained.map((look) => (
            <li key={look}>
              <LineSample look={look} />
              {legend[look]}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

/** A piece of line, as in the picture. Decorative: words stand beside it. */
export function LineSample({ look }: { look: LineLook }) {
  return (
    <svg className={styles.sample} width="28" height="8" aria-hidden="true">
      <g data-look={look} data-weight={2}>
        <path d="M0 4H28" />
        {isDouble(look) ? <path d="M0 4H28" className={styles.gap} /> : null}
      </g>
    </svg>
  );
}
