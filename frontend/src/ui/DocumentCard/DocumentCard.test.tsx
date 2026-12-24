import { RouterProvider } from 'react-aria-components';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import { DocumentCard } from './DocumentCard';

const base = { title: 'Lease.pdf', thumbnail: <span data-testid="thumb" /> };

describe('DocumentCard', () => {
  it('opens via a named button', async () => {
    const onOpen = vi.fn();
    render(
      <ul>
        <DocumentCard {...base} onOpen={onOpen} />
      </ul>,
    );
    await userEvent.click(screen.getByRole('button', { name: 'Lease.pdf' }));
    expect(onOpen).toHaveBeenCalled();
  });

  it('renders a link when given href', () => {
    render(
      <ul>
        <DocumentCard {...base} href="/documents/1" />
      </ul>,
    );
    expect(screen.getByRole('link', { name: 'Lease.pdf' })).toHaveAttribute('href', '/documents/1');
  });

  it('hands routerOptions to the router with its link', async () => {
    const navigate = vi.fn();
    render(
      <RouterProvider navigate={navigate}>
        <ul>
          <DocumentCard {...base} href="/home?document=1" routerOptions={{ state: { drawers: { document: true } } }} />
        </ul>
      </RouterProvider>,
    );
    await userEvent.setup().click(screen.getByRole('link', { name: 'Lease.pdf' }));
    expect(navigate).toHaveBeenCalledWith('/home?document=1', { state: { drawers: { document: true } } });
  });

  it('selects with a named checkbox and marks state', async () => {
    const onSel = vi.fn();
    const { container } = render(
      <ul>
        <DocumentCard {...base} onOpen={() => {}} selectLabel="Select Lease.pdf" isSelected onSelectionChange={onSel} newLabel="New" />
      </ul>,
    );
    expect(container.querySelector('li')).toHaveAttribute('data-selected', 'true');
    expect(container.querySelector('li')).toHaveAttribute('data-changed', 'true');
    await userEvent.click(screen.getByRole('checkbox', { name: 'Select Lease.pdf' }));
    expect(onSel).toHaveBeenCalledWith(false);
  });

  it('shows one quiet line, names its labels and holds quick actions', () => {
    render(
      <ul>
        <DocumentCard
          {...base}
          onOpen={() => {}}
          meta="Hoa Lâm Power, Nov 30"
          labels={[
            { id: 'a', name: 'Taxes', color: '#4878B8' },
            { id: 'b', name: 'Home' },
          ]}
          quickActions={<button type="button">Download</button>}
        />
      </ul>,
    );
    expect(screen.getByText('Hoa Lâm Power, Nov 30')).toBeInTheDocument();
    expect(screen.getByRole('img', { name: 'Taxes, Home' })).toHaveAttribute('title', 'Taxes, Home');
    expect(screen.getByRole('button', { name: 'Download' })).toBeInTheDocument();
  });

  it('keeps a very long title in the accessible name while clamping visually', () => {
    const long = `${'Quarterly_statement_'.repeat(6)}final.pdf`;
    render(
      <ul>
        <DocumentCard {...base} title={long} onOpen={() => {}} />
      </ul>,
    );
    expect(screen.getByRole('button', { name: long })).toBeInTheDocument();
    expect(readFileSync(resolve(__dirname, 'DocumentCard.module.css'), 'utf8')).toMatch(/\.nameText\s*\{[^}]*-webkit-line-clamp:\s*2/);
  });

  it('shows a short name and speaks the whole one', () => {
    render(
      <ul>
        <DocumentCard {...base} title="Lease" fullName="Lease.pdf" onOpen={() => {}} />
      </ul>,
    );
    expect(screen.getByRole('button', { name: 'Lease.pdf' })).toHaveTextContent('Lease');
  });

  it('takes the width its shape needs on a shelf', () => {
    const { container } = render(
      <ul>
        <DocumentCard {...base} ratio={1.5} onOpen={() => {}} />
      </ul>,
    );
    const card = container.querySelector('li')!;
    expect(card.style.getPropertyValue('--ratio')).toBe('1.5');
    expect(card).toHaveAttribute('data-shaped', 'true');
  });
});

it('says a document is new in words, and what is going on with it in place of the quiet line', () => {
  const { container } = render(
    <ul>
      <DocumentCard {...base} onOpen={() => {}} newLabel="New" status={<span>OCR 3/12</span>} meta="PDF" />
    </ul>,
  );
  const details = container.querySelector('[data-details]');
  expect(details).toHaveTextContent('New');
  expect(details).toHaveTextContent('OCR 3/12');
  expect(screen.queryByText('PDF')).not.toBeInTheDocument();
});

it('reports the open when it is a link too', async () => {
  const onOpen = vi.fn();
  render(<RouterProvider navigate={() => undefined}><ul><DocumentCard {...base} href="/documents/1" onOpen={onOpen} /></ul></RouterProvider>);
  await userEvent.click(screen.getByRole('link', { name: 'Lease.pdf' }));
  expect(onOpen).toHaveBeenCalled();
});
