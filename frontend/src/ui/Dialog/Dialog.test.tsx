import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { useState } from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { Button } from '../Button';
import { Dialog, type DialogProps } from './Dialog';

function Harness({ isDismissable }: { isDismissable?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onPress={() => setOpen(true)}>Open</Button>
      <Dialog
        title="Delete document"
        isOpen={open}
        onOpenChange={setOpen}
        isDismissable={isDismissable}
        actions={<Button onPress={() => setOpen(false)}>Cancel</Button>}
      >
        Are you sure?
      </Dialog>
    </>
  );
}

describe('Dialog', () => {
  it('renders closed by default and opens with an accessible name from its title', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Open' }));
    expect(await screen.findByRole('dialog', { name: 'Delete document' })).toBeInTheDocument();
    expect(screen.getByText('Are you sure?')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Delete document' })).toBeInTheDocument();
  });

  it('closes on Escape and returns focus to the trigger', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const trigger = screen.getByRole('button', { name: 'Open' });
    await user.click(trigger);
    await screen.findByRole('dialog');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it('keeps focus inside while open', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'Open' }));
    const dialog = await screen.findByRole('dialog');
    await user.tab();
    await user.tab();
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });

  it('activates footer actions with Enter', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'Open' }));
    await screen.findByRole('dialog');
    await user.tab();
    await user.keyboard('{Enter}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('shows an icon tile and a help link', () => {
    render(
      <Dialog
        isOpen
        title="Retry OCR for 3 documents"
        icon={<span data-testid="dialog-icon" />}
        helpLink={<a href="#help">What does this do?</a>}
        actions={<button type="button">Retry</button>}
      >
        body
      </Dialog>,
    );
    expect(screen.getByRole('dialog', { name: 'Retry OCR for 3 documents' })).toBeInTheDocument();
    expect(screen.getByTestId('dialog-icon').closest('[data-icon-tile]')).not.toBeNull();
    expect(screen.getByRole('link', { name: 'What does this do?' })).toBeInTheDocument();
  });
});

describe('Dialog: a click beside it', () => {
  // The overlay around the dialog, where a click lands when it misses the dialog.
  const beside = () => screen.getByRole('dialog').parentElement!.parentElement!;

  function Open({ actions, children, ...props }: Partial<DialogProps>) {
    const [open, setOpen] = useState(true);
    return (
      <Dialog title="Rename" isOpen={open} onOpenChange={setOpen} actions={actions} {...props}>
        {children}
      </Dialog>
    );
  }
  const cancel = <Button>Cancel</Button>;

  it('closes one that only asks something', async () => {
    const user = userEvent.setup();
    render(<Open actions={cancel}>Are you sure?</Open>);
    await user.click(beside());
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('keeps one with fields open, with what was typed', async () => {
    const user = userEvent.setup();
    render(
      <Open actions={cancel}>
        <input aria-label="Name" />
      </Open>,
    );
    await user.type(screen.getByLabelText('Name'), 'Hóa đơn');
    await user.click(beside());
    expect(screen.getByLabelText('Name')).toHaveValue('Hóa đơn');
    await waitFor(() => expect(screen.getByLabelText('Name')).toHaveFocus());
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('closes a picker without buttons, which offers no other way out on a phone', async () => {
    const user = userEvent.setup();
    render(
      <Open>
        <input aria-label="Find" />
      </Open>,
    );
    await user.click(beside());
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('does as told when the caller decides', async () => {
    const user = userEvent.setup();
    render(
      <Open actions={cancel} isDismissable={false}>
        Working…
      </Open>,
    );
    await user.click(beside());
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });
});

describe('Dialog layout', () => {
  it('keeps a top-anchored dialog (and its footer) inside the viewport', () => {
    const css = readFileSync(resolve(__dirname, 'Dialog.module.css'), 'utf8');
    const modal = css.match(/\.modal\s*\{([^}]*)\}/)?.[1] ?? '';
    expect(modal).toMatch(/max-height:\s*calc\(100dvh - min\(10vh, 96px\) - var\(--s-4\)\)/);
  });
});
