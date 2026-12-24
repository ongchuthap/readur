import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { copyText } from '../copyText';

const clipboard = (value: unknown) => Object.defineProperty(navigator, 'clipboard', { configurable: true, value });

/** What a browser would copy: the selection of the focused field. */
let copied: string | null = null;
const execCommand = vi.fn();

beforeEach(() => {
  copied = null;
  execCommand.mockImplementation(() => {
    const field = document.activeElement as HTMLTextAreaElement;
    copied = field.value.slice(field.selectionStart, field.selectionEnd);
    return true;
  });
  Object.defineProperty(document, 'execCommand', { configurable: true, value: execCommand });
});

afterEach(() => {
  clipboard(undefined);
  document.body.replaceChildren();
});

describe('copyText', () => {
  it('uses the clipboard where the browser has one', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    clipboard({ writeText });
    await copyText('Hóa đơn');
    expect(writeText).toHaveBeenCalledWith('Hóa đơn');
    expect(execCommand).not.toHaveBeenCalled();
  });

  it('copies over plain HTTP, where there is no clipboard, and gives the focus back', async () => {
    clipboard(undefined);
    document.body.innerHTML = '<div role="dialog"><button>Copy</button></div>';
    const button = document.querySelector('button')!;
    button.focus();
    let inside = false;
    execCommand.mockImplementation(() => {
      inside = document.querySelector('[role="dialog"]')!.contains(document.activeElement);
      copied = (document.activeElement as HTMLTextAreaElement).value;
      return true;
    });
    await copyText('http://192.168.1.5:8000/shared/abc');
    expect(copied).toBe('http://192.168.1.5:8000/shared/abc');
    expect(inside).toBe(true);
    expect(button).toHaveFocus();
    expect(document.querySelector('textarea')).toBeNull();
  });

  it('copies the selection when the clipboard is refused', async () => {
    clipboard({ writeText: vi.fn().mockRejectedValue(new Error('denied')) });
    await copyText('abc');
    expect(copied).toBe('abc');
  });

  it('says so when nothing could be copied', async () => {
    clipboard(undefined);
    execCommand.mockReturnValue(false);
    await expect(copyText('abc')).rejects.toThrow();
  });
});
