import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const get = vi.fn();
vi.mock('../../../services/api', () => ({ default: { get: (...a: unknown[]) => get(...a) } }));

import { ACTIVE_SYNC_POLL_MS, SOURCES_CHANGED_EVENT, SYNC_POLL_MS, useSourcesList } from '../useSourcesList';

const setHidden = (value: boolean) => {
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => value });
  document.dispatchEvent(new Event('visibilitychange'));
};
const pass = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
const answer = (...sources: object[]) => get.mockResolvedValue({ data: sources });

describe('useSourcesList', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    get.mockReset();
    answer({ id: 'a', status: 'idle' });
  });

  afterEach(() => {
    vi.useRealTimers();
    delete (document as { hidden?: boolean }).hidden;
  });

  it('is null until loaded, then checks once a minute', async () => {
    const { result } = renderHook(() => useSourcesList());
    expect(result.current).toBeNull();
    await pass(0);
    expect(result.current).toEqual([{ id: 'a', status: 'idle' }]);
    expect(get).toHaveBeenCalledWith('/sources');
    await pass(SYNC_POLL_MS);
    expect(get).toHaveBeenCalledTimes(2);
  });

  it('checks every ten seconds while something syncs', async () => {
    answer({ id: 'a', status: 'syncing' });
    renderHook(() => useSourcesList());
    await pass(0);
    await pass(ACTIVE_SYNC_POLL_MS);
    expect(get).toHaveBeenCalledTimes(2);
  });

  it('pauses while the tab is hidden and loads again when it is shown', async () => {
    renderHook(() => useSourcesList());
    await pass(0);
    await act(async () => setHidden(true));
    await pass(SYNC_POLL_MS * 3);
    expect(get).toHaveBeenCalledTimes(1);
    await act(async () => setHidden(false));
    expect(get).toHaveBeenCalledTimes(2);
  });

  it('loads again when a screen changes a source, and keeps the list when that fails', async () => {
    const { result } = renderHook(() => useSourcesList());
    await pass(0);
    answer({ id: 'b', status: 'idle' });
    await act(async () => void window.dispatchEvent(new CustomEvent(SOURCES_CHANGED_EVENT)));
    expect(result.current).toEqual([{ id: 'b', status: 'idle' }]);
    get.mockRejectedValue(new Error('down'));
    await pass(SYNC_POLL_MS);
    expect(result.current).toEqual([{ id: 'b', status: 'idle' }]);
  });
});
