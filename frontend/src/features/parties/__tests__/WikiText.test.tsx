import { useState } from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, useLocation } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import '../../../test/test-utils';
import { partyService, relationService } from '../../../services/api';
import { WikiField } from '../WikiField';
import { namesIn, WikiText } from '../WikiText';

vi.mock('../../../services/api', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  relationService: { resolve: vi.fn() },
  partyService: { list: vi.fn() },
}));

const resolve = vi.mocked(relationService.resolve);
const party = (id: string, name: string, kind = 'person') => ({ id, kind, name, tentative: false });
const KNOWN: Record<string, object> = {
  'Nguyễn Văn An': { party: party('p-1', 'Nguyễn Văn An') },
  'Hợp đồng thuê nhà': { document: { id: 'd-1', name: 'Hợp đồng thuê nhà' } },
  'Lê Hoa': { candidates: [party('p-2', 'Lê Hoa'), party('p-3', 'Lê Hoa (Huế)')] },
};

function Url() {
  const { pathname, search } = useLocation();
  return <output data-testid="url">{pathname + search}</output>;
}
const show = (text: string) =>
  render(
    <MemoryRouter initialEntries={['/documents?document=d-9']}>
      <p data-testid="text">
        <WikiText>{text}</WikiText>
      </p>
      <Url />
    </MemoryRouter>,
  );

beforeEach(() => {
  resolve.mockImplementation(
    async (names) => ({ data: names.map((name) => ({ name, party: null, document: null, candidates: [], ...KNOWN[name] })) }) as never,
  );
});

describe('[[Name]]', () => {
  it('is found once each, on one line, without spaces around it', () => {
    expect(namesIn('[[An]] và [[ An ]], [[Bình\nx]] [[]] [Cúc] [[Dũng]]')).toEqual(['An', 'Dũng']);
  });

  it('asks for nothing when there is none', () => {
    show('Không có tên nào');
    expect(screen.getByTestId('text')).toHaveTextContent('Không có tên nào');
    expect(resolve).not.toHaveBeenCalled();
  });

  it('links to the record or the document of that name and leaves the rest as written', async () => {
    show('Hỏi [[Nguyễn Văn An]] về [[Hợp đồng thuê nhà]] và [[Ai đó]].');
    expect(await screen.findByRole('link', { name: 'Nguyễn Văn An' })).toHaveAttribute('href', '/people?party=p-1');
    expect(screen.getByRole('link', { name: 'Hợp đồng thuê nhà' })).toHaveAttribute('href', '/documents?document=d-1');
    expect(screen.getByTestId('text')).toHaveTextContent('Hỏi Nguyễn Văn An về Hợp đồng thuê nhà và [[Ai đó]].');
    expect(resolve).toHaveBeenCalledTimes(1);
  });

  it('offers a choice when several records have the name', async () => {
    show('Gặp [[Lê Hoa]]');
    await userEvent.click(await screen.findByRole('button', { name: 'Lê Hoa, 2 records' }));
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Lê Hoa (Huế)' }));
    await waitFor(() => expect(screen.getByTestId('url')).toHaveTextContent('/people?party=p-3'));
  });
});

describe('writing [[Name]]', () => {
  it('offers the records whose name begins like that and completes it', async () => {
    vi.mocked(partyService.list).mockResolvedValue({ data: { parties: [party('p-1', 'Nguyễn Văn An')], total: 1 } } as never);
    function Box() {
      const [text, setText] = useState('');
      return <WikiField label="Note" value={text} onChange={setText} />;
    }
    render(<Box />);
    const box = screen.getByRole('textbox', { name: 'Note' });
    // "[[" stands for one bracket.
    await userEvent.type(box, 'Hỏi [[[[nguyen v');
    expect(box).toHaveValue('Hỏi [[nguyen v');
    await userEvent.click(await screen.findByRole('button', { name: 'Nguyễn Văn An' }));
    expect(partyService.list).toHaveBeenLastCalledWith({ query: 'nguyen v', limit: 5 });
    expect(box).toHaveValue('Hỏi [[Nguyễn Văn An]] ');
    expect(box).toHaveFocus();
    expect(screen.queryByRole('group', { name: 'Names to link' })).not.toBeInTheDocument();
  });
});
