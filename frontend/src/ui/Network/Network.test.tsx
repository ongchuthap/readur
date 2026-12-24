import { useState } from 'react';
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import '../../test/test-utils';
import { FamilyTree } from './FamilyTree';
import { Network, type NetworkLine } from './Network';
import { NodeCard } from './NodeCard';
import { nearestTowards, type NetworkNode } from './Sheet';

const node = (id: string, more: Partial<NetworkNode> = {}): NetworkNode => ({ id, name: id, label: `${id}, friend`, ...more });
const LEGEND = { stated: 'On record', proposed: 'Suggested', together: 'In the same documents', child: 'Parents and child', ended: 'Over' };
const LINES: NetworkLine[] = [
  { a: 'an', b: 'binh', look: 'stated' },
  { a: 'binh', b: 'cuc', look: 'together', weight: 3 },
];

function Picture({ onSelect = () => undefined }: { onSelect?: (id: string | null) => void }) {
  const [selected, setSelected] = useState<string | null>(null);
  const select = (id: string | null) => {
    setSelected(id);
    onSelect(id);
  };
  return (
    <Network
      label="Around Khôi"
      middle={{ id: 'khoi', name: 'Khôi' }}
      nodes={['an', 'binh', 'cuc', 'dung'].map((id) => node(id))}
      lines={LINES}
      selectedId={selected}
      onSelect={select}
      legend={LEGEND}
    />
  );
}
const card = (name: string) => screen.getByRole('button', { name: `${name}, friend` });

describe('nearestTowards', () => {
  const points = [
    { x: 0, y: 0 },
    { x: 200, y: 0 },
    { x: 90, y: 100 },
    { x: -200, y: 30 },
  ];
  it('takes the card straight ahead rather than a closer one to the side', () => {
    expect(nearestTowards(points, 0, { x: 1, y: 0 })).toBe(1);
    expect(nearestTowards(points, 0, { x: 0, y: 1 })).toBe(2);
  });
  it('stays when nothing lies that way', () => {
    expect(nearestTowards(points, 0, { x: 0, y: -1 })).toBeNull();
  });
});

describe('Network', () => {
  it('is a named list in the order given, the one in the middle first and no button', () => {
    render(<Picture />);
    const items = within(screen.getByRole('list', { name: 'Around Khôi' })).getAllByRole('listitem');
    expect(items.map((li) => within(li).queryByRole('button')?.textContent ?? li.textContent)).toEqual([
      'Khôi', 'anan, friend', 'binhbinh, friend', 'cuccuc, friend', 'dungdung, friend',
    ]);
  });

  it('explains only the lines that are drawn', () => {
    render(<Picture />);
    expect(screen.getByText('On record')).toBeInTheDocument();
    expect(screen.getByText('In the same documents')).toBeInTheDocument();
    expect(screen.queryByText('Suggested')).not.toBeInTheDocument();
  });

  it('draws the lines to the one in the middle', () => {
    const { container } = render(
      <Network
        label="Around Khôi"
        middle={{ id: 'khoi', name: 'Khôi' }}
        nodes={[node('an'), node('binh')]}
        lines={[{ a: 'khoi', b: 'an', look: 'stated' }, { a: 'nobody', b: 'an', look: 'together' }]}
        onSelect={() => undefined}
        legend={LEGEND}
      />,
    );
    expect(container.querySelectorAll('g[transform] > g')).toHaveLength(1);
  });

  it('selects a card and marks whom it is linked with; pressing it again or Escape lets go', async () => {
    const onSelect = vi.fn();
    const { container } = render(<Picture onSelect={onSelect} />);
    await userEvent.click(card('binh'));
    expect(card('binh')).toHaveAttribute('aria-pressed', 'true');
    expect(card('an')).toHaveAttribute('data-linked');
    expect(card('dung')).not.toHaveAttribute('data-linked');
    expect(container.querySelectorAll('g[data-off]')).toHaveLength(0);
    await userEvent.click(card('an'));
    expect(container.querySelectorAll('g[data-off]')).toHaveLength(1);
    await userEvent.click(card('an'));
    expect(onSelect).toHaveBeenLastCalledWith(null);
    await userEvent.click(card('dung'));
    await userEvent.keyboard('{Escape}');
    expect(onSelect).toHaveBeenLastCalledWith(null);
  });

  it('is one stop for Tab, and arrows go from card to card', async () => {
    render(<Picture />);
    await userEvent.tab();
    expect(card('an')).toHaveFocus();
    await userEvent.keyboard('{End}');
    expect(card('dung')).toHaveFocus();
    await userEvent.keyboard('{Home}');
    expect(card('an')).toHaveFocus();
    // Some way leads on from every card.
    await userEvent.keyboard('{ArrowUp}{ArrowDown}{ArrowLeft}{ArrowRight}');
    expect(card('an')).not.toHaveFocus();
    await userEvent.tab();
    expect(document.body).toHaveFocus();
  });
});

describe('FamilyTree', () => {
  it('reads from the oldest generation down and draws couples and children', async () => {
    const onSelect = vi.fn();
    const { container } = render(
      <FamilyTree
        label="Family of Khôi"
        rows={[[node('binh'), node('hoa')], [node('khoi', { isMiddle: true })]]}
        couples={[{ a: 'binh', b: 'hoa', look: 'ended' }]}
        parentages={[{ parents: ['binh', 'hoa'], child: 'khoi', look: 'child' }]}
        onSelect={onSelect}
        legend={LEGEND}
      />,
    );
    const cards = within(screen.getByRole('list', { name: 'Family of Khôi' })).getAllByRole('button');
    expect(cards.map((c) => c.getAttribute('data-middle'))).toEqual([null, null, 'true']);
    expect(container.querySelectorAll('svg g[data-look="child"]').length).toBeGreaterThan(0);
    expect(screen.getByText('Parents and child')).toBeInTheDocument();
    expect(screen.getByText('Over')).toBeInTheDocument();
    // Whom it is about is where the keyboard comes in.
    await userEvent.tab();
    expect(card('khoi')).toHaveFocus();
    await userEvent.keyboard('{ArrowUp}{Enter}');
    expect(onSelect).toHaveBeenCalledWith(expect.stringMatching(/binh|hoa/));
  });
});

describe('NodeCard', () => {
  it('is a button only when pressing it does something', () => {
    render(<NodeCard name="An" line="Friend" />);
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
    expect(screen.getByText('An')).toBeInTheDocument();
  });
});
