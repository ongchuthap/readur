import { beforeEach, describe, expect, test, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { LabelLearning, LabelSuggestion, LearnedLabel } from '../../../services/api';
import { ToastProvider } from '../../../ui';
import type { LabelData } from '../../labels';
import { LabelSuggestionList } from '../LabelSuggestionList';
import { LearningPanel } from '../LearningPanel';
import { howSure } from '../howSure';
import { useLabelLearning } from '../useLabelLearning';

const learning = vi.hoisted(() => ({
  status: vi.fn(),
  setMode: vi.fn(),
  learn: vi.fn(),
  suggestions: vi.fn(),
  refuse: vi.fn(),
}));
const labels = vi.hoisted(() => ({ bulkAssign: vi.fn() }));
vi.mock('../../../services/api', () => ({
  labelLearningService: learning,
  labelService: labels,
  apiErrorMessage: () => null,
}));

const answer = <T,>(data: T) => Promise.resolve({ data });
const suggestion = (id: string, given_by: string | null, because: string[] = []): LabelSuggestion => ({
  label_id: id,
  name: `Label ${id}`,
  color: '#0969da',
  background_color: null,
  icon: null,
  given_by,
  sure: false,
  because,
});

const onAccept = vi.fn();
const onTakeOff = vi.fn();
function showList(suggestions: LabelSuggestion[], on: string[] = []) {
  learning.suggestions.mockReturnValue(answer({ document_id: 'd', mode: 'suggest', suggestions }));
  const has = on.map((id) => ({ id, name: `Label ${id}`, color: '#0969da' }) as LabelData);
  return render(
    <ToastProvider>
      <LabelSuggestionList documentId="d" labels={has} version="1" onAccept={onAccept} onTakeOff={onTakeOff} />
    </ToastProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  learning.refuse.mockReturnValue(answer(null));
  labels.bulkAssign.mockReturnValue(answer(null));
});

describe('suggested labels', () => {
  test('one is accepted by giving it, with the reason beside it', async () => {
    showList([suggestion('a', null, ['tiền điện', 'EVN'])]);
    expect(await screen.findByText('because of: tiền điện, EVN')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Yes, Label a belongs here' }));
    expect(onAccept).toHaveBeenCalledWith(expect.objectContaining({ label_id: 'a' }));
    expect(screen.queryByText('Label a')).not.toBeInTheDocument();
  });

  test('a refused one is remembered, and comes back when that failed', async () => {
    learning.refuse.mockImplementationOnce(() => Promise.reject(new Error('offline')));
    showList([suggestion('a', null)]);
    const refuse = await screen.findByRole('button', { name: 'No, Label a does not belong here' });
    await userEvent.click(refuse);
    expect(await screen.findByText('Could not save your answer')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'No, Label a does not belong here' }));
    expect(learning.refuse).toHaveBeenCalledTimes(2);
    expect(screen.queryByText('Label a')).not.toBeInTheDocument();
  });

  test('one a machine gave is confirmed or taken off', async () => {
    showList([suggestion('a', 'ai'), suggestion('b', 'model', ['EVN'])], ['a', 'b']);
    expect(await screen.findByText('added by AI')).toBeInTheDocument();
    expect(screen.getByText('added automatically, because of: EVN')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Yes, Label a belongs here' }));
    expect(labels.bulkAssign).toHaveBeenCalledWith(['d'], ['a'], 'add');
    await userEvent.click(screen.getByRole('button', { name: 'No, Label b does not belong here' }));
    expect(onTakeOff).toHaveBeenCalledWith('b');
    expect(learning.refuse).not.toHaveBeenCalled();
  });

  test('what was decided by hand meanwhile is not asked', async () => {
    showList([suggestion('a', null), suggestion('b', 'ai'), suggestion('c', null)], ['a']);
    expect(await screen.findByText('Label c')).toBeInTheDocument();
    expect(within(screen.getByRole('list')).getAllByRole('listitem')).toHaveLength(1);
  });

  test('many are shown three at a time', async () => {
    showList(['a', 'b', 'c', 'd', 'e'].map((id) => suggestion(id, null)));
    await screen.findByText('Label a');
    expect(screen.queryByText('Label d')).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Show all 5' }));
    expect(screen.getByText('Label e')).toBeInTheDocument();
  });
});

const STATE: LabelLearning = {
  mode: 'suggest',
  learning: false,
  trained_at: null,
  documents: 0,
  took_ms: null,
  least_examples: 6,
  labels: [],
};

function Panel() {
  return <LearningPanel learning={useLabelLearning()} />;
}

test('the panel changes the mode and learns again', async () => {
  learning.status.mockReturnValue(answer(STATE));
  learning.setMode.mockReturnValue(answer({ ...STATE, mode: 'apply' }));
  learning.learn.mockReturnValue(answer({ ...STATE, mode: 'apply', learning: true }));
  render(
    <ToastProvider>
      <Panel />
    </ToastProvider>,
  );
  expect(await screen.findByText('Learns by itself once a label is on 6 documents')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('radio', { name: 'Add by itself' }));
  expect(learning.setMode).toHaveBeenCalledWith('apply');
  expect(await screen.findByText(/New documents get the labels Readur is sure of/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Learn again now' }));
  await waitFor(() => expect(screen.getByRole('button', { name: /Learning/ })).toBeInTheDocument());
});

test('how sure it is, is said in words', () => {
  const t = ((_: string, options: string | { defaultValue: string }) =>
    typeof options === 'string' ? options : options.defaultValue) as never;
  const label = (change: Partial<LearnedLabel>): LearnedLabel => ({
    label_id: 'a',
    name: 'A',
    color: '#0969da',
    examples: 8,
    trust: 'too_few',
    precision: null,
    recall: null,
    others: 0,
    ...change,
  });
  expect(howSure(t, label({ examples: 2 }), 6)).toMatch(/^Give it to/);
  expect(howSure(t, label({}), 6)).toBe('Not learned yet');
  expect(howSure(t, label({ trust: 'sure', precision: 0.96 }), 6)).toMatch(/^Sure/);
  expect(howSure(t, label({ trust: 'silent' }), 6)).toMatch(/^No pattern/);
});
