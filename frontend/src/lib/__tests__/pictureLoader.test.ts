import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createPictureLoader } from '../pictureLoader';

const settle = () => new Promise((r) => setTimeout(r, 0));

/** A load that answers when told to. */
function later() {
  let answer: (url: string | null) => void = () => undefined;
  const load = vi.fn(() => new Promise<string | null>((r) => (answer = r)));
  return { load, answer: (url: string | null) => answer(url) };
}

describe('createPictureLoader', () => {
  const revoke = vi.fn();
  beforeEach(() => {
    revoke.mockClear();
    URL.revokeObjectURL = revoke;
  });
  afterEach(() => vi.restoreAllMocks());

  it('loads a few at a time and starts the next when one is there', async () => {
    const loader = createPictureLoader({ maxInFlight: 1, cacheSize: 5 });
    const [first, second] = [later(), later()];
    const done = vi.fn();
    loader.request('a', first.load, done);
    loader.request('b', second.load, done);
    expect(first.load).toHaveBeenCalledTimes(1);
    expect(second.load).not.toHaveBeenCalled();
    first.answer('blob:a');
    await settle();
    expect(done).toHaveBeenCalledWith('blob:a');
    expect(second.load).toHaveBeenCalledTimes(1);
  });

  it('loads what two ask for once, and answers later askers from memory', async () => {
    const loader = createPictureLoader({ maxInFlight: 2, cacheSize: 5 });
    const picture = later();
    const [one, two, three] = [vi.fn(), vi.fn(), vi.fn()];
    loader.request('a', picture.load, one);
    loader.request('a', picture.load, two);
    picture.answer('blob:a');
    await settle();
    loader.request('a', picture.load, three);
    await settle();
    expect(picture.load).toHaveBeenCalledTimes(1);
    for (const done of [one, two, three]) expect(done).toHaveBeenCalledWith('blob:a');
  });

  it('does not start what was cancelled while it waited', async () => {
    const loader = createPictureLoader({ maxInFlight: 1, cacheSize: 5 });
    const [first, second] = [later(), later()];
    loader.request('a', first.load, vi.fn());
    loader.request('b', second.load, vi.fn())();
    first.answer('blob:a');
    await settle();
    expect(second.load).not.toHaveBeenCalled();
  });

  it('gives up the picture used longest ago when it is full', async () => {
    const loader = createPictureLoader({ maxInFlight: 3, cacheSize: 2 });
    for (const key of ['a', 'b']) loader.request(key, async () => `blob:${key}`, vi.fn());
    await settle();
    expect(loader.cached('a')).toBe('blob:a');
    loader.request('c', async () => 'blob:c', vi.fn());
    await settle();
    expect(revoke).toHaveBeenCalledWith('blob:b');
    expect(loader.cached('b')).toBeNull();
    expect(loader.cached('a')).toBe('blob:a');
  });

  it('says when there is no picture', async () => {
    const loader = createPictureLoader({ maxInFlight: 1, cacheSize: 2 });
    const done = vi.fn();
    loader.request('a', async () => null, done);
    loader.request('b', () => Promise.reject(new Error('down')), done);
    await settle();
    await settle();
    expect(done.mock.calls).toEqual([[null], [null]]);
    // A failure may pass; a missing picture stays missing.
    expect(loader.hasNone('a')).toBe(true);
    expect(loader.hasNone('b')).toBe(false);
  });
});
