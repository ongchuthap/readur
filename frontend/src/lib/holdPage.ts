let holds = 0;

const ask = (event: BeforeUnloadEvent) => event.preventDefault();

/** Has the browser ask before the page is closed or reloaded, until the returned function is called. */
export function holdPage(): () => void {
  holds += 1;
  if (holds === 1) window.addEventListener('beforeunload', ask);
  let held = true;
  return () => {
    if (!held) return;
    held = false;
    holds -= 1;
    if (holds === 0) window.removeEventListener('beforeunload', ask);
  };
}
