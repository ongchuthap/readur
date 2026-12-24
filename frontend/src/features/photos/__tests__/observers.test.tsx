import { act, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Photo } from '../../../types/generated';

const image = vi.hoisted(() => vi.fn());
vi.mock('../../../services/api', () => ({ photoService: { image }, faceService: {} }));

import { PhotoGrid } from '../PhotoGrid';
import { Picture, smallPictures } from '../Picture';

/** Observers made by the page, to report crossings by hand: several at once, as in a fast scroll. */
const observers: { report: (...crossings: boolean[]) => void; element?: Element }[] = [];

beforeEach(() => {
  observers.length = 0;
  smallPictures.reset();
  image.mockResolvedValue('blob:one');
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      private entry;
      constructor(callback: IntersectionObserverCallback) {
        this.entry = {
          report: (...crossings: boolean[]) =>
            act(() =>
              callback(crossings.map((isIntersecting) => ({ isIntersecting }) as IntersectionObserverEntry), this as never),
            ),
        } as (typeof observers)[number];
        observers.push(this.entry);
      }
      observe(element: Element) {
        this.entry.element = element;
      }
      disconnect() {}
    },
  );
});
afterEach(() => void vi.unstubAllGlobals());

it('loads older photos when their end came into view and left again in one report', () => {
  const onMore = vi.fn();
  render(<PhotoGrid photos={[] as Photo[]} selected={new Set()} onToggle={vi.fn()} onOpen={vi.fn()} hasMore onMore={onMore} />);
  observers[0].report(false);
  expect(onMore).not.toHaveBeenCalled();
  observers[0].report(false, true, false);
  expect(onMore).toHaveBeenCalledTimes(1);
});

it('shows a picture that left and came back in one report', async () => {
  const { container } = render(<Picture of={{ photo: 'ph-1' }} />);
  observers[0].report(false, true);
  await waitFor(() => expect(container.querySelector('img')).toHaveAttribute('src', 'blob:one'));
});
