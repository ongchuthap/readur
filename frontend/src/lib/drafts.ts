import { useState } from 'react';

const PREFIX = 'readur.draft.';

export function savedDraft(key: string): string | null {
  try {
    return window.sessionStorage.getItem(PREFIX + key) || null;
  } catch {
    return null;
  }
}

function saveDraft(key: string, text: string | null) {
  try {
    if (text === null) window.sessionStorage.removeItem(PREFIX + key);
    else window.sessionStorage.setItem(PREFIX + key, text);
  } catch {
    // Storage off or full: the text is still in the field.
  }
}

export interface Draft {
  text: string;
  setText: (text: string) => void;
  /** Forgets the draft and starts over: the text was sent, or is not wanted any more. */
  discard: () => void;
}

/**
 * Text being written, kept in this browser tab until it is sent: closing the field, looking at
 * something else or reloading the page does not lose it.
 */
export function useDraft(key: string, initial = ''): Draft {
  const [text, show] = useState(() => savedDraft(key) ?? initial);
  const setText = (next: string) => {
    show(next);
    saveDraft(key, next && next !== initial ? next : null);
  };
  return { text, setText, discard: () => setText(initial) };
}

/** For signing out: what one person wrote is not for the next. */
export function clearDrafts(): void {
  try {
    const storage = window.sessionStorage;
    const keys = Array.from({ length: storage.length }, (_, i) => storage.key(i));
    for (const key of keys) if (key?.startsWith(PREFIX)) storage.removeItem(key);
  } catch {
    // Storage off: nothing was kept.
  }
}
