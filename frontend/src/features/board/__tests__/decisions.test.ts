import type { TFunction } from 'i18next';
import { describe, expect, it } from 'vitest';
import type { SourceArrivals } from '../arrivals';
import { decisions, topCauses, type Waiting } from '../decisions';
import { lane, review } from './homeTestUtils';

/** The English default with its values put in. */
const t = ((_key: string, text: string, values: Record<string, unknown> = {}) =>
  text.replace(/\{\{(\w+)\}\}/g, (_, name: string) => String(values[name]))) as unknown as TFunction;

const lanes = (...list: ReturnType<typeof lane>[]) => list as unknown as SourceArrivals[];
const decide = (waiting: Partial<Waiting>) => decisions({ reviews: {}, failed: undefined, lanes: undefined, ...waiting }, t, 'en');
const mention = (name: string, over = {}) => ({ kind: 'person', name, document_count: 2, candidates: [], ...over });

describe('decisions', () => {
  it('is empty while nothing is known', () => {
    expect(decide({})).toEqual({ rows: [], total: 0 });
  });

  it('puts broken, doubtful and silent sources first and leaves healthy ones out', () => {
    const busy = [1, 2, 1, 1, 2, 0];
    const { rows, total } = decide({
      lanes: lanes(
        lane('ok', [1]),
        lane('off', [1], { enabled: false, status: 'error' }),
        lane('a', [1], { name: 'Share', status: 'error' }),
        lane('b', [1], { name: 'Mail', status: 'warning' }),
        lane('c', busy, { name: 'Scanner', last_arrival_at: new Date(Date.now() - 3 * 86_400_000).toISOString() }),
      ),
      reviews: { person: review({ mention_total: 1, mentions: [mention('Mai')] as never }) },
    });
    expect(rows.map((r) => r.title)).toEqual(['Share cannot be read', 'Mail needs a look', 'Scanner has gone quiet', 'Who is “Mai”?']);
    expect(rows[0].to).toBe('/sources?section=connections&source=a');
    expect(rows[2].detail).toMatch(/^The last document came 3 days? ago$|^The last document came 3/);
    expect(total).toBe(4);
  });

  it('asks about records that look alike, and once for all facts to check', () => {
    const pair = (first: string, second: string, id: string) => ({
      first: { id: `${id}1`, kind: 'person', name: first },
      second: { id: `${id}2`, kind: 'person', name: second },
      reason: 'the same phone',
    });
    const { rows, total } = decide({
      reviews: {
        person: review({ duplicates: [pair('An', 'An', 'x'), pair('An', 'Ân', 'y')] as never, proposal_total: 6 }),
      },
    });
    expect(rows.map((r) => r.title)).toEqual(['Are the two records of An one?', 'Are An and Ân the same?', '6 facts to check']);
    expect(rows[0].detail).toBe('Both have the same phone');
    expect(total).toBe(3);
  });

  it('lets people and organisations take turns, and counts names beyond those listed', () => {
    const { rows, total } = decide({
      reviews: {
        person: review({ mention_total: 40, mentions: [mention('A'), mention('B')] as never }),
        organization: review({ mention_total: 2, mentions: [mention('X', { kind: 'organization' })] as never }),
      },
    });
    expect(rows.map((r) => r.title)).toEqual(['Who is “A”?', 'What is “X”?', 'Who is “B”?']);
    expect(rows.map((r) => r.to)).toEqual(['/contacts/review', '/contacts/review', '/contacts/review']);
    expect(total).toBe(42);
  });
});

describe('topCauses', () => {
  it('names the two most frequent causes in plain words, without server paths', () => {
    const path = "OCR extraction failed: OCR failed for '/app/uploads/documents/abc.pdf' after trying multiple strategies.";
    const doc = 'OCR extraction failed: None of the DOC extraction tools (antiword, catdoc, wvText) are available or working.';
    const causes = topCauses([
      { id: '1', error_message: doc, failure_reason: 'other' },
      { id: '2', error_message: path, failure_reason: 'ocr_memory_limit' },
      { id: '3', error_message: path, failure_reason: 'ocr_memory_limit' },
      { id: '4', failure_reason: 'Quota reached' },
    ]);
    expect(causes).toHaveLength(2);
    expect(causes.join(' ')).not.toContain('/app/uploads');
    expect(causes).toContain("Can't read .doc files: install antiword or catdoc");
  });
});
