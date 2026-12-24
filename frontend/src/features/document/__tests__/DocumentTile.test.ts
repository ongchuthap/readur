import { describe, expect, it, vi } from 'vitest';

vi.mock('../../../services/api', () => ({ documentService: {} }));

import type { DocumentGlance } from '../../../types/generated';
import { shortDay, tileMeta, tileRatio } from '../DocumentTile';

const NOW = Date.parse('2026-12-24T12:00:00Z');
const glance = (over: Partial<DocumentGlance>): DocumentGlance => ({
  document_type: null,
  correspondent: null,
  document_date: null,
  due_date: null,
  is_photo: false,
  width: null,
  height: null,
  taken_at: null,
  place: null,
  ...over,
});
const meta = (over: Partial<DocumentGlance>) =>
  tileMeta({ id: 'a', mime_type: 'application/pdf', created_at: '2026-12-24T11:55:00Z', glance: glance(over) }, 'en', NOW);

describe('tileMeta', () => {
  it('says who sent a paper and when it is from', () => {
    expect(meta({ correspondent: 'Hoa Lâm Power', document_type: 'Invoice', document_date: '2026-11-30' })).toBe('Hoa Lâm Power, Nov 30');
    expect(meta({ document_type: 'Invoice' })).toBe('Invoice');
  });

  it('puts a deadline ahead first, and says nothing of one that is past', () => {
    expect(meta({ correspondent: 'EVN', due_date: '2026-12-24' })).toBe('Dec 24, EVN');
    expect(meta({ correspondent: 'EVN', due_date: '2026-12-23' })).toBe('EVN');
  });

  it('says when and where a photo was taken', () => {
    expect(meta({ is_photo: true, taken_at: '2024-09-19T23:30:00', place: 'Sa Pa', correspondent: 'Canon' })).toBe('Sep 19, 2024, Sa Pa');
  });

  it('falls back to the type and the age', () => {
    expect(meta({})).toMatch(/^PDF, 5 min/);
    expect(tileMeta({ id: 'a', mime_type: 'image/png', created_at: '2026-12-24T11:55:00Z' }, 'en', NOW)).toMatch(/^PNG, 5 min/);
  });
});

describe('shortDay', () => {
  it('keeps the day whatever the time zone and names another year', () => {
    expect(shortDay('2026-01-01', 'en', new Date(NOW))).toBe('Jan 1');
    expect(shortDay('2025-12-31T23:59:59', 'en', new Date(NOW))).toBe('Dec 31, 2025');
    expect(shortDay('soon', 'en')).toBe('');
  });
});

describe('tileRatio', () => {
  it('keeps the shape of a picture within what a row can carry', () => {
    expect(tileRatio(glance({ width: 3000, height: 2000 }))).toBe(1.5);
    expect(tileRatio(glance({ width: 9000, height: 1000 }))).toBe(1.9);
    expect(tileRatio(glance({ width: 500, height: 5000 }))).toBe(0.55);
  });

  it('takes any other thing for a sheet of A4', () => {
    expect(tileRatio(undefined)).toBeCloseTo(0.707, 3);
    expect(tileRatio(glance({ height: 10 }))).toBeCloseTo(0.707, 3);
  });
});
