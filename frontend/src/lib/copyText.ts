/**
 * Puts text on the clipboard; rejects when the browser does not let us. Over plain HTTP, as when
 * Readur is opened by the machine's address, browsers have no `navigator.clipboard`: there the
 * text is selected in a field nobody sees and copied like any other selection.
 */
export async function copyText(text: string): Promise<void> {
  if (navigator.clipboard) {
    try {
      return await navigator.clipboard.writeText(text);
    } catch {
      // Not allowed here (an embedded page, say): the selection may still be copied.
    }
  }
  if (!copySelected(text)) throw new Error('The browser did not copy the text');
}

function copySelected(text: string): boolean {
  const focused = document.activeElement as HTMLElement | null;
  const field = document.createElement('textarea');
  field.value = text;
  field.readOnly = true;
  field.className = 'visually-hidden';
  field.style.whiteSpace = 'pre';
  field.setAttribute('aria-hidden', 'true');
  // An open dialog takes the focus back from everything outside it, and with it the selection.
  (focused?.closest('[role="dialog"], [role="alertdialog"]') ?? document.body).append(field);
  field.focus({ preventScroll: true });
  field.setSelectionRange(0, text.length);
  try {
    // Deprecated, but the only way to copy on a page that is not served over HTTPS.
    return document.execCommand('copy');
  } finally {
    field.remove();
    focused?.focus({ preventScroll: true });
  }
}
