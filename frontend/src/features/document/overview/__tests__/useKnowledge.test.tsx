import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';

const service = vi.hoisted(() => ({ get: vi.fn() }));
vi.mock('../../../../services/api', () => ({ knowledgeService: service }));

import { ANALYSIS_POLL_MS, useKnowledge } from '../useKnowledge';

const answer = (analysis_status: string | null, analyzed_at: string | null) => ({
  data: { profile: { analysis_status, analyzed_at } },
});

const flush = () => act(async () => void (await vi.advanceTimersByTimeAsync(0)));

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe('useKnowledge', () => {
  test('reports the end of an analysis it followed', async () => {
    const onAnalyzed = vi.fn();
    service.get.mockResolvedValueOnce(answer('processing', null)).mockResolvedValue(answer('completed', '2026-01-01'));
    const { result } = renderHook(() => useKnowledge('d1', onAnalyzed));
    await flush();
    expect(result.current.isAnalyzing).toBe(true);
    expect(onAnalyzed).not.toHaveBeenCalled();
    await act(async () => void (await vi.advanceTimersByTimeAsync(ANALYSIS_POLL_MS)));
    expect(onAnalyzed).toHaveBeenCalledTimes(1);
    expect(result.current.isAnalyzing).toBe(false);
  });

  test('reports an analysis that began and ended between two looks', async () => {
    const onAnalyzed = vi.fn();
    service.get.mockResolvedValueOnce(answer(null, null)).mockResolvedValue(answer('completed', '2026-01-01'));
    const { result } = renderHook(() => useKnowledge('d1', onAnalyzed));
    await flush();
    expect(onAnalyzed).not.toHaveBeenCalled();
    await act(async () => void (await result.current.refresh()));
    expect(onAnalyzed).toHaveBeenCalledTimes(1);
    // Looking again at the same analysis is no news.
    await act(async () => void (await result.current.refresh()));
    expect(onAnalyzed).toHaveBeenCalledTimes(1);
  });
});
