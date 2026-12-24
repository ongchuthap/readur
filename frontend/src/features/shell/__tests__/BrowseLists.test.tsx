import { act, render, screen, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { labelService } from '../../../services/api';
import { AllDocuments, LabelsList } from '../BrowseLists';
import { LABELS_CHANGED_EVENT, topCollections, useCollections } from '../useCollections';

vi.mock('../../../services/api', () => ({ default: { get: vi.fn() }, labelService: { list: vi.fn() } }));

const mockedLabels = vi.mocked(labelService.list);
const label = (id: string, name: string, document_count: number) => ({
  id,
  name,
  color: '#4878B8',
  document_count,
  user_id: 'u1',
  created_at: '',
  updated_at: '',
  source_count: 0,
});
const answer = (...labels: ReturnType<typeof label>[]) => mockedLabels.mockResolvedValue({ data: labels } as never);

function Lists() {
  return (
    <>
      <AllDocuments />
      <LabelsList labels={useCollections()} />
    </>
  );
}
const show = (path = '/documents') =>
  render(
    <MemoryRouter initialEntries={[path]}>
      <Lists />
    </MemoryRouter>,
  );
const labels = () => within(screen.getByRole('navigation', { name: 'Labels' }));
const changed = () => act(async () => void window.dispatchEvent(new CustomEvent(LABELS_CHANGED_EVENT)));

beforeEach(() => {
  mockedLabels.mockReset();
  answer();
});

describe('labels', () => {
  it('asks for counts and lists the most used first with their counts', async () => {
    answer(label('a', 'Receipts', 3), label('b', 'Medical', 12), label('c', 'Taxes', 7));
    show();
    expect(await labels().findByRole('link', { name: /Medical/ })).toHaveAttribute('href', '/documents?label=b');
    expect(mockedLabels).toHaveBeenCalledWith(true);
    expect(
      labels()
        .getAllByRole('link')
        .map((l) => l.textContent),
    ).toEqual(['Medical12', 'Taxes7', 'Receipts3', 'All labels']);
  });

  it('says when there are none and leads to managing them', async () => {
    show();
    expect(await labels().findByText('No labels yet')).toBeInTheDocument();
    expect(labels().getByRole('link', { name: 'All labels' })).toHaveAttribute('href', '/settings/labels');
  });

  it('marks the label on screen, or all documents without one', async () => {
    answer(label('a', 'Receipts', 3), label('b', 'Medical', 1));
    const { unmount } = show('/documents?label=b');
    expect(await labels().findByRole('link', { name: /Medical/ })).toHaveAttribute('aria-current', 'page');
    expect(labels().getByRole('link', { name: /Receipts/ })).not.toHaveAttribute('aria-current');
    expect(screen.getByRole('link', { name: 'All documents' })).not.toHaveAttribute('aria-current');
    unmount();
    show();
    expect(screen.getByRole('link', { name: 'All documents' })).toHaveAttribute('aria-current', 'page');
  });

  it('loads again when a screen changes a label, and keeps the list when that fails', async () => {
    show();
    await labels().findByText('No labels yet');
    answer(label('n', 'Shoulder injury', 9));
    await changed();
    expect(await labels().findByRole('link', { name: /Shoulder injury/ })).toBeInTheDocument();
    mockedLabels.mockRejectedValueOnce(new Error('down'));
    await changed();
    expect(labels().getByRole('link', { name: /Shoulder injury/ })).toBeInTheDocument();
  });

  it('shows eight at most, those with most documents first, then by name', () => {
    const top = topCollections(Array.from({ length: 11 }, (_, i) => label(String(i), `L${i}`, i % 3)) as never);
    expect(top).toHaveLength(8);
    expect(top.slice(0, 4).map((l) => l.name)).toEqual(['L2', 'L5', 'L8', 'L1']);
  });
});
