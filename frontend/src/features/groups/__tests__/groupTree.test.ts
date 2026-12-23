import { describe, expect, test } from 'vitest';
import type { DocumentGroup } from '../../../services/api';
import { ancestorIds, flattenGroups, visibleNodes } from '../groupTree';

const group = (id: string, name: string, parent_id: string | null = null): DocumentGroup => ({
  id,
  name,
  parent_id,
  document_count: 0,
  created_at: '',
  updated_at: '',
});

const GROUPS = [
  group('y26', '2026', 'bills'),
  group('home', 'Nhà'),
  group('bills', 'Hóa đơn', 'home'),
  group('work', 'Công việc'),
  group('tax', 'Thuế', 'work'),
];

describe('group tree', () => {
  test('lists every group under its parent, siblings by name', () => {
    expect(flattenGroups(GROUPS).map((n) => [n.group.id, n.depth, n.path.join('/')])).toEqual([
      ['work', 0, 'Công việc'],
      ['tax', 1, 'Công việc/Thuế'],
      ['home', 0, 'Nhà'],
      ['bills', 1, 'Nhà/Hóa đơn'],
      ['y26', 2, 'Nhà/Hóa đơn/2026'],
    ]);
  });

  test('the sidebar unfolds only the branch that is open', () => {
    const ids = (open: string | null) => visibleNodes(GROUPS, open).map((n) => n.group.id);
    expect(ids(null)).toEqual(['work', 'home']);
    expect(ids('home')).toEqual(['work', 'home', 'bills']);
    expect(ids('bills')).toEqual(['work', 'home', 'bills', 'y26']);
    expect(ids('gone')).toEqual(['work', 'home']);
  });

  test('ancestors include the group itself', () => {
    expect([...ancestorIds(GROUPS, 'y26')]).toEqual(['y26', 'bills', 'home']);
  });
});
