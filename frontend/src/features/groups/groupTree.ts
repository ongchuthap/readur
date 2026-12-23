import type { DocumentGroup } from '../../services/api';

/** A group with its place in the tree. */
export interface GroupNode {
  group: DocumentGroup;
  /** 0 at the top level. */
  depth: number;
  /** Names from the top level down to this group. */
  path: string[];
}

/** Every group in reading order: each one followed by the groups nested in it, by name. */
export function flattenGroups(groups: readonly DocumentGroup[]): GroupNode[] {
  const children = new Map<string | null, DocumentGroup[]>();
  for (const group of groups) {
    const siblings = children.get(group.parent_id) ?? [];
    siblings.push(group);
    children.set(group.parent_id, siblings);
  }
  const out: GroupNode[] = [];
  const visit = (parent: string | null, depth: number, path: string[]) => {
    const siblings = children.get(parent) ?? [];
    for (const group of [...siblings].sort((a, b) => a.name.localeCompare(b.name))) {
      const here = [...path, group.name];
      out.push({ group, depth, path: here });
      visit(group.id, depth + 1, here);
    }
  };
  visit(null, 0, []);
  return out;
}

/** `id` and every group above it. */
export function ancestorIds(groups: readonly DocumentGroup[], id: string | null): Set<string> {
  const byId = new Map(groups.map((g) => [g.id, g]));
  const out = new Set<string>();
  let current = id === null ? undefined : byId.get(id);
  while (current && !out.has(current.id)) {
    out.add(current.id);
    current = current.parent_id === null ? undefined : byId.get(current.parent_id);
  }
  return out;
}

/** The nodes a sidebar shows: the top level, and what is inside `openId` and its ancestors. */
export function visibleNodes(groups: readonly DocumentGroup[], openId: string | null): GroupNode[] {
  const open = ancestorIds(groups, openId);
  return flattenGroups(groups).filter(
    ({ group }) => group.parent_id === null || open.has(group.parent_id),
  );
}
