import type { ReactNode } from 'react';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import '../../../test/test-utils';
import { faceService, partyService, relationService } from '../../../services/api';
import type { Mention, PartyCatalogue, PartyFact, PartyRecord, PartyReview } from '../../../types/generated';
import { ToastProvider } from '../../../ui';
import { forgetCatalogue } from '../catalogue';
import { DocumentParties } from '../DocumentParties';
import Contacts from '../Contacts';

vi.mock('../../../services/api', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  faceService: { groups: vi.fn() },
  photoService: { list: vi.fn(async () => ({ data: { photos: [], total: 0 } })), image: vi.fn() },
  relationService: Object.fromEntries(
    ['around', 'mentions', 'myself', 'setMyself', 'setOffDiagram', 'linking', 'setLinking', 'resolve'].map((name) => [name, vi.fn()]),
  ),
  partyService: Object.fromEntries(
    [
      'catalogue', 'list', 'get', 'create', 'rename', 'delete', 'documents', 'addFact', 'updateFact', 'deleteFact',
      'decide', 'ofDocument', 'link', 'unlink', 'review', 'settle', 'merge', 'separate', 'markDistinct', 'dates',
      'export', 'import', 'services', 'recognise', 'accountsOf',
    ].map((name) => [name, vi.fn()]),
  ),
}));

const m = vi.mocked(partyService);
const relations = vi.mocked(relationService);
const answer = <T,>(data: T) => ({ data }) as never;

const field = (key: string, shape: string, en: string, rest = {}) => ({
  key, kind: 'person', group: 'person.1', shape, vi: `${en} (vi)`, en, hint: null, many: false, core: false, secret: false, ai: false, inverse: null, ...rest,
});
const CATALOGUE = {
  roles: [{ key: 'issuer', vi: 'Bên ban hành', en: 'Issuer' }, { key: 'party_b', vi: 'Bên B', en: 'Party B' }],
  groups: [{ key: 'person.1', kind: 'person', vi: 'Danh tính', en: 'Identity' }],
  fields: [
    field('birth.date', 'date', 'Date of birth', { core: true }),
    field('phone', 'contact', 'Phone', { many: true, core: true }),
    field('id.national', 'id', 'ID card', { secret: true }),
    field('id.passport', 'id', 'Passport', { secret: true }),
    field('rel.father', 'relation', 'Father'),
    field('rel.mother', 'relation', 'Mother'),
    field('marriage', 'event', 'Marriage'),
  ],
} as unknown as PartyCatalogue;

const AN = { id: 'p-1', kind: 'person' as const, name: 'Nguyễn Văn An' };
const fact = (id: string, key: string, rest: Partial<PartyFact>): PartyFact => ({
  id, party: AN, field: key, label: null, value: '', related: null, start: null, start_min: null, start_max: null, end: null,
  end_min: null, end_max: null, place: null, number: null, issuer: null, note: null, document: null, quote: null,
  service: null, identifier: null, url: null, details: null, logins: [],
  origin: 'user', status: 'accepted', masked: false, warning: null, created_at: '', updated_at: '', ...rest,
});
const ID_CARD = fact('f-id', 'id.national', { value: '••••123', masked: true, end: '1/1/2031', warning: 'id_birth_year' });
const record = (rest: Partial<PartyRecord> = {}): PartyRecord => ({
  ...AN,
  life: { born: '12/3/1985', died: null, age: 41, deceased: false, memorial_lunar: null, next_memorial: null },
  facts: [
    fact('f-born', 'birth.date', { start: '12/3/1985', start_min: '1985-03-12', start_max: '1985-03-12', document: { id: 'd-2', name: 'ks.pdf' } }),
    ID_CARD,
    fact('f-id2', 'id.passport', { value: '••••567', start: '20/1/2017', start_min: '2017-01-20', start_max: '2017-01-20' }),
    fact('f-dad', 'rel.father', { value: 'Nguyễn Văn Bình', related: { id: 'p-9', kind: 'person', name: 'Nguyễn Văn Bình' } }),
    fact('f-wed', 'marriage', { value: 'Đăng ký kết hôn', start: '2010', start_min: '2010-01-01', start_max: '2010-12-31', place: 'Hà Nội' }),
    fact('f-new', 'phone', {
      value: '0912345678', status: 'proposed', origin: 'ai', quote: 'ĐT: 0912345678', document: { id: 'd-1', name: 'don.pdf' },
    }),
  ],
  incoming: [
    { fact_id: 'f-son', field: 'rel.father', party: { id: 'p-2', kind: 'person', name: 'Nguyễn Văn Bi' }, label: { vi: 'Con', en: 'Child' }, value: '', start: null, end: null },
  ],
  hidden_incoming: 0,
  merged: [],
  is_self: false,
  off_diagram: false,
  document_count: 1,
  created_at: '',
  updated_at: '',
  ...rest,
});
const MENTION: Mention = {
  kind: 'person', name: 'Trần Thị Cúc', document_count: 7, documents: [{ id: 'd-9', name: 'hopdong.pdf' }],
  roles: ['party_b'], numbers: [], candidates: [{ id: 'p-3', kind: 'person', name: 'Cúc Trần' }], party_id: 'p-12',
  likely: [{
    party: { id: 'p-3', kind: 'person', name: 'Cúc Trần', tentative: false }, probability: 0.6,
    reasons: [{ clue: 'name', agrees: true, bits: 9 }, { clue: 'phone', agrees: true, bits: 8 }, { clue: 'birth_year', agrees: false, bits: -5 }],
  }],
};
const REVIEW: PartyReview = {
  mentions: [MENTION], mention_total: 1, proposals: [], proposal_total: 0,
  duplicates: [{ first: AN, second: { id: 'p-4', kind: 'person', name: 'Anh An' }, reason: '0912345678' }],
};

function Url() {
  const { pathname, search } = useLocation();
  return <output data-testid="url">{pathname + search}</output>;
}

function show(children: ReactNode, path = '/people') {
  return render(
    <ToastProvider>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="*" element={<>{children}<Url /></>} />
        </Routes>
      </MemoryRouter>
    </ToastProvider>,
  );
}
const page = (path?: string) => show(<Contacts />, path);
const NOTHING: PartyReview = { mentions: [], mention_total: 0, proposals: [], proposal_total: 0, duplicates: [] };
const drawer = async () => {
  const panel = await screen.findByRole('dialog', { name: AN.name });
  await within(panel).findByRole('switch', { name: 'Show every field' });
  return panel;
};

beforeEach(() => {
  forgetCatalogue();
  m.catalogue.mockResolvedValue(answer(CATALOGUE));
  m.services.mockResolvedValue(answer({ services: [], categories: [], id_kinds: [] }));
  m.review.mockImplementation(async (kind) => answer(kind === 'person' ? REVIEW : NOTHING));
  vi.mocked(faceService.groups).mockResolvedValue(answer([]));
  relations.linking.mockResolvedValue(answer({ enabled: true, pending: 3 }));
  relations.around.mockResolvedValue(answer({ nodes: [] }));
  relations.mentions.mockResolvedValue(answer({ mentions: [], document_total: 0 }));
  m.get.mockResolvedValue(answer(record()));
  m.list.mockResolvedValue(
    answer({
      parties: [{ ...AN, description: 'Bác sĩ', photo_document_id: null, birth_date: '12/3/1985', death_date: null, document_count: 1, proposed_count: 1, updated_at: '2026-12-01T00:00:00Z' }],
      total: 1,
    }),
  );
});

describe('people', () => {
  it('lists records and opens one in the drawer', async () => {
    page();
    await userEvent.click(await screen.findByRole('row', { name: /Nguyễn Văn An/ }));
    expect(await drawer()).toBeInTheDocument();
    expect(screen.getByTestId('url')).toHaveTextContent('/people?party=p-1');
    expect(m.list).toHaveBeenCalledWith({ kind: 'person', query: undefined, limit: 50, offset: 0 });
  });

  it('stays behind a document the page was reloaded with', async () => {
    page('/people?party=p-1&document=d-1');
    await waitFor(() => expect(m.get).toHaveBeenCalled());
    await screen.findByRole('row', { name: /Nguyễn Văn An/ });
    expect(screen.queryByRole('dialog', { name: AN.name })).toBeNull();
  });

  it('offers a first record when there is none', async () => {
    m.list.mockResolvedValue(answer({ parties: [], total: 0 }));
    m.create.mockResolvedValue(answer(record()));
    page();
    expect(await screen.findByText('No people yet')).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole('button', { name: 'New person' })[0]);
    await userEvent.type(screen.getByRole('textbox', { name: 'Full name' }), 'Nguyễn Văn An');
    await userEvent.click(screen.getByRole('button', { name: 'Create' }));
    expect(m.create).toHaveBeenCalledWith({ kind: 'person', name: 'Nguyễn Văn An' });
    expect(await drawer()).toBeInTheDocument();
  });

  it('says what a number does not agree with, and shows it only when asked', async () => {
    page('/people?party=p-1');
    const panel = await drawer();
    expect(within(panel).getByText('••••123')).toBeInTheDocument();
    expect(within(panel).getByText(/does not match the year of birth/)).toBeInTheDocument();
    // A date says when; the document it was read in is only its source.
    expect(within(panel).getByText('Date of birth').nextSibling).toHaveTextContent('12/3/1985');
    expect(within(panel).getByText('expires 1/1/2031')).toBeInTheDocument();
    m.get.mockResolvedValue(answer(record({ facts: [{ ...ID_CARD, value: '001085000123', masked: false }] })));
    await userEvent.click(within(panel).getByRole('button', { name: 'Show secret values' }));
    expect(await within(panel).findByText('001085000123')).toBeInTheDocument();
    expect(m.get).toHaveBeenLastCalledWith('p-1', true);
  });

  it('reads a masked value in full before it is edited', async () => {
    page('/people?party=p-1');
    const panel = await drawer();
    m.get.mockResolvedValue(answer(record({ facts: [{ ...ID_CARD, value: '001085000123', masked: false }] })));
    m.updateFact.mockResolvedValue(answer(record()));
    await userEvent.click(within(panel).getByRole('button', { name: 'Edit ID card' }));
    const number = await screen.findByRole('textbox', { name: 'Number' });
    expect(number).toHaveValue('001085000123');
    await userEvent.clear(screen.getByRole('textbox', { name: 'Expires on' }));
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(m.updateFact).toHaveBeenCalledWith('f-id', expect.objectContaining({ value: '001085000123', end: null, place: null }));
  });

  it('records a fact with only what was typed', async () => {
    m.addFact.mockResolvedValue(answer(record()));
    page('/people?party=p-1');
    const panel = await drawer();
    await userEvent.click(within(panel).getByRole('button', { name: 'Phone' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'Value' }), '0987654321');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(m.addFact).toHaveBeenCalledWith('p-1', { field: 'phone', value: '0987654321' });
    await waitFor(() => expect(screen.queryByRole('textbox', { name: 'Value' })).toBeNull());
  });

  it('shows every field when asked', async () => {
    page('/people?party=p-1');
    const panel = await drawer();
    expect(within(panel).queryByRole('button', { name: 'Mother' })).toBeNull();
    await userEvent.click(within(panel).getByRole('switch', { name: 'Show every field' }));
    expect(within(panel).getByRole('button', { name: 'Mother' })).toBeInTheDocument();
  });

  it('records a proposed fact, quoting the document', async () => {
    m.decide.mockResolvedValue(answer(1));
    page('/people?party=p-1');
    const panel = await drawer();
    const found = within(panel).getByRole('region', { name: 'Found in documents, not checked' });
    expect(found).toHaveTextContent('ĐT: 0912345678');
    await userEvent.click(within(found).getByRole('button', { name: 'Record Phone' }));
    expect(m.decide).toHaveBeenCalledWith(['f-new'], true);
  });

  it('puts a life in order and shows relations from both sides', async () => {
    page('/people?party=p-1');
    const panel = await drawer();
    await userEvent.click(within(panel).getByRole('tab', { name: 'Timeline' }));
    const events = within(within(panel).getByRole('tabpanel')).getAllByRole('listitem');
    expect(events.map((e) => e.textContent)).toEqual([
      '12/3/1985Date of birth',
      '2010MarriageĐăng ký kết hônHà Nộiaged about 25',
      '20/1/2017Passport••••567aged 31',
    ]);
    await userEvent.click(within(panel).getByRole('tab', { name: 'Relations' }));
    const relations = within(within(panel).getByRole('tabpanel')).getAllByRole('listitem');
    expect(relations).toHaveLength(2);
    expect(relations[0]).toHaveTextContent('Nguyễn Văn BìnhFather');
    expect(relations[1]).toHaveTextContent('Nguyễn Văn BiChild');
  });

  it('settles names and look-alikes', async () => {
    m.settle.mockResolvedValue(answer(record()));
    m.merge.mockResolvedValue(answer(record()));
    page('/contacts/review');
    const names = await screen.findByRole('region', { name: 'Names without a record' });
    expect(names).toHaveTextContent('Party B');
    expect(names).toHaveTextContent('and 6 more');
    expect(names).toHaveTextContent('Cúc Trần: same phone number, different year of birth');
    expect(within(names).getByRole('link', { name: 'Who it appears with' })).toHaveAttribute('href', '/relations?around=p-12');
    await userEvent.click(within(names).getByRole('button', { name: 'It is Cúc Trần' }));
    expect(m.settle).toHaveBeenCalledWith({ kind: 'person', name: 'Trần Thị Cúc', action: 'link', party_id: 'p-3' });

    await userEvent.click(screen.getByRole('button', { name: 'Merge…' }));
    await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Anh An' }));
    expect(m.merge).toHaveBeenCalledWith('p-4', 'p-1');
  });

  it('puts the days of people and organisations in one order', async () => {
    const EVN = { id: 'p-7', kind: 'organization' as const, name: 'EVN' };
    m.dates.mockImplementation(async (kind) =>
      answer(
        kind === 'person'
          ? [{ date: '2027-02-06', kind: 'memorial', party: AN, fact_id: 'f', field: 'death.date', years: 5, lunar: '29/12' }]
          : [{ date: '2027-01-15', kind: 'expiry', party: EVN, fact_id: 'g', field: 'id.licence', years: null, lunar: null }],
      ),
    );
    page('/contacts/upcoming');
    expect(await screen.findByText('Death anniversary, 29/12 in the lunar calendar, 5 years')).toBeInTheDocument();
    expect(screen.getAllByRole('link', { name: /^(EVN|Nguyễn Văn An)$/ }).map((a) => a.textContent)).toEqual(['EVN', AN.name]);
    expect(m.dates.mock.calls).toEqual([['person', 90], ['organization', 90]]);
    await userEvent.click(screen.getByRole('radio', { name: '365 days' }));
    await waitFor(() => expect(m.dates).toHaveBeenLastCalledWith('organization', 365));
  });

  it('opens a record over the page it was named on', async () => {
    page('/contacts/review');
    const alike = await screen.findByRole('region', { name: 'Records that look alike' });
    await userEvent.click(within(alike).getByRole('link', { name: AN.name }));
    expect(await drawer()).toBeInTheDocument();
    expect(screen.getByTestId('url')).toHaveTextContent('/contacts/review?party=p-1');
  });

  it('counts the decisions of both kinds', async () => {
    m.review.mockResolvedValue(answer(REVIEW));
    page();
    const views = screen.getByRole('navigation', { name: 'Views' });
    expect(await within(views).findByRole('link', { name: /To decide\D*4/ })).toHaveAttribute('href', '/contacts/review');
  });

  it.each([
    ['/people?view=review', '/contacts/review'],
    ['/organizations?view=dates&party=p-1', '/contacts/upcoming?party=p-1'],
  ])('sends the old address %s to %s', async (from, to) => {
    m.dates.mockResolvedValue(answer([]));
    page(from);
    await waitFor(() => expect(screen.getByTestId('url').textContent).toBe(to));
  });

  it('asks for a new record when the address says so, and forgets it when closed', async () => {
    page('/organizations?new=1');
    const dialog = await screen.findByRole('dialog', { name: 'New organisation' });
    await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.getByTestId('url').textContent).toBe('/organizations'));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('reads an address book and says what was left out', async () => {
    m.import.mockResolvedValue(answer({ created: 2, updated: 1, facts_added: 5, skipped: ['Card 3 has no name'] }));
    page();
    await userEvent.click(await screen.findByRole('button', { name: 'More actions' }));
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Import address book' }));
    const input = screen.getByLabelText('Choose file', { selector: 'input' });
    await userEvent.upload(input, new File(['BEGIN:VCARD'], 'a.vcf', { type: 'text/vcard' }));
    expect(await screen.findByText('2 new records, 1 already there, 5 facts added')).toBeInTheDocument();
    expect(screen.getByText('Card 3 has no name')).toBeInTheDocument();
  });
});

describe('what the archive says about a record', () => {
  const tentative = { id: 'p-20', kind: 'organization', name: 'Công ty Hoa Sen', tentative: true };

  it('lists who is in the same documents and where it is named', async () => {
    relations.around.mockResolvedValue(
      answer({ nodes: [{ party: tentative, group: 'papers', kind: 'together', relations: [], shared: { papers: 4, photo_sessions: 0 } }] }),
    );
    const named = (place: string, rest: object) => ({ place, document: null, party: null, quote: null, date: null, ...rest });
    const paper = (n: number) => named('text', { document: { id: `d-${n}`, name: `giay ${n}.pdf` } });
    relations.mentions.mockImplementation(async (_, params) =>
      answer({
        mentions: params?.offset ? [paper(8)] : [named('comment', { document: { id: 'd-7', name: 'don.pdf' }, quote: 'hỏi anh An' }), paper(1)],
        document_total: 2,
      }),
    );
    page('/people?party=p-1');
    await drawer();
    await userEvent.click(screen.getByRole('tab', { name: 'Relations' }));
    expect(screen.getByRole('link', { name: 'Show in the diagram' })).toHaveAttribute('href', '/relations?around=p-1');
    const often = await screen.findByRole('region', { name: 'Often in the same documents' });
    expect(often).toHaveTextContent('4 documents, not confirmed yet');
    expect(within(often).getByRole('link', { name: tentative.name })).toHaveAttribute('href', '/relations?around=p-20');
    const where = screen.getByRole('region', { name: 'Named in' });
    expect(where).toHaveTextContent('don.pdfin a commenthỏi anh An');
    await userEvent.click(within(where).getByRole('button', { name: 'Show more' }));
    expect(relations.mentions).toHaveBeenLastCalledWith('p-1', { limit: 8, offset: 1 });
    expect(await within(where).findByRole('link', { name: 'giay 8.pdf' })).toBeInTheDocument();
    expect(within(where).queryByRole('button', { name: 'Show more' })).not.toBeInTheDocument();
  });

  it('says which record is the user and leaves one out of the diagrams', async () => {
    page('/people?party=p-1');
    const panel = await drawer();
    const choose = async (name: string) => {
      await userEvent.click(within(panel).getByRole('button', { name: 'More actions' }));
      await userEvent.click(await screen.findByRole('menuitem', { name }));
    };
    await choose('This is me');
    expect(relations.setMyself).toHaveBeenCalledWith('p-1');
    m.get.mockResolvedValue(answer(record({ is_self: true, off_diagram: true })));
    await choose('Leave out of the diagrams');
    expect(relations.setOffDiagram).toHaveBeenCalledWith('p-1', true);
    expect(await within(panel).findByText('You')).toBeInTheDocument();
    await choose('This is not me');
    expect(relations.setMyself).toHaveBeenLastCalledWith(null);
    await userEvent.click(screen.getByRole('tab', { name: 'Relations' }));
    expect(screen.queryByRole('link', { name: 'Show in the diagram' })).not.toBeInTheDocument();
  });

  it('is found on its own until it is turned off', async () => {
    page('/contacts/review');
    const linking = await screen.findByRole('switch', { name: /Find people and organisations in documents/ });
    expect(linking).toBeChecked();
    expect(screen.getByText('3 documents still to be read')).toBeInTheDocument();
    await userEvent.click(linking);
    expect(relations.setLinking).toHaveBeenCalledWith(false);
  });
});

describe('the parties of a document', () => {
  it('names them with their role and links another', async () => {
    m.ofDocument.mockResolvedValue(
      answer({
        parties: [{ party: AN, roles: ['issuer'], printed_name: 'Ng. V. An', origin: 'auto', reason: '001085000123' }],
        suggested: [{ party: { id: 'p-7', kind: 'person', name: 'Lê Thị Dung' }, roles: [], printed_name: null, origin: 'auto', reason: '0909 111 222' }],
        unsettled: [MENTION],
      }),
    );
    m.link.mockResolvedValue(answer(null));
    show(<DocumentParties documentId="d-1" />);
    const block = await screen.findByRole('region', { name: 'People and organisations' });
    expect(within(block).getByRole('link', { name: AN.name })).toHaveAttribute('href', '/people?party=p-1');
    expect(block).toHaveTextContent('Issuer, printed as “Ng. V. An”, recognised by 001085000123');
    expect(block).toHaveTextContent('Trần Thị Cúc');

    m.list.mockResolvedValue(answer({ parties: [{ id: 'p-5', kind: 'organization', name: 'EVN' }], total: 1 }));
    await userEvent.click(within(block).getByRole('button', { name: 'Add' }));
    await userEvent.type(screen.getByRole('searchbox', { name: 'Find a record' }), 'evn');
    await userEvent.click(await screen.findByRole('button', { name: 'EVN' }));
    await userEvent.click(screen.getByRole('checkbox', { name: 'Party B' }));
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(m.link).toHaveBeenCalledWith('d-1', 'p-5', ['party_b']);
  });
});
