import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { KindMark } from './KindMark';

describe('KindMark', () => {
  it('tells kinds apart by icon, not only by colour, and stays silent beside the name it belongs to', () => {
    const kinds = ['person', 'organization', 'document', 'photo', 'place', 'source'] as const;
    const drawn = kinds.map((kind) => {
      const { container, unmount } = render(<KindMark kind={kind} />);
      const mark = container.firstElementChild!;
      expect(mark).toHaveAttribute('aria-hidden', 'true');
      const icon = mark.querySelector('svg')!.innerHTML;
      unmount();
      return icon;
    });
    expect(new Set(drawn).size).toBe(kinds.length);
  });
});
