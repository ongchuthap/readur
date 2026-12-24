import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, useLocation } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import '../../../test/test-utils';
import { partyService, relationService } from '../../../services/api';
import type { PartyCatalogue } from '../../../types/generated';
import { ToastProvider } from '../../../ui';
import { forgetCatalogue } from '../../parties/catalogue';
import RelationsPage from '../RelationsPage';
import { AROUND, CONNECTION, EVERYBODY_FEW, EVIDENCE, FAMILY, GROUPED, party, relation } from './fixtures';

vi.mock('../../photos/RecordPhotos', () => ({ FaceAvatar: () => null, RecordPhotos: () => null }));
vi.mock('../../photos/usePhotoData', () => ({ useFaces: () => new Map() }));
vi.mock('../../../services/api', async (importOriginal) => {
  const all = (names: string[]) => Object.fromEntries(names.map((name) => [name, vi.fn()]));
  return {
    ...(await importOriginal<object>()),
    partyService: all(['catalogue', 'services', 'get', 'list', 'review', 'decide']),
    relationService: all(['around', 'aroundDocument', 'family', 'connection', 'evidence', 'clusters', 'myself', 'mentions']),
  };
});

const parties = vi.mocked(partyService);
const relations = vi.mocked(relationService);
const answer = <T,>(data: T) => ({ data }) as never;
const CATALOGUE = { roles: [{ key: 'party_b', vi: 'Bên B', en: 'Party B' }], groups: [], fields: [] } as unknown as PartyCatalogue;

function Url() {
  const { pathname, search } = useLocation();
  return <output data-testid="url">{pathname + search}</output>;
}
const show = (search = '') =>
  render(
    <ToastProvider>
      <MemoryRouter initialEntries={[`/relations${search}`]}>
        <RelationsPage />
        <Url />
      </MemoryRouter>
    </ToastProvider>,
  );
const url = () => screen.getByTestId('url').textContent;

beforeEach(() => {
  vi.clearAllMocks();
  forgetCatalogue();
  parties.catalogue.mockResolvedValue(answer(CATALOGUE));
  parties.services.mockResolvedValue(answer({ services: [], categories: [], id_kinds: [] }));
  parties.review.mockResolvedValue(answer({ mentions: [], mention_total: 0, proposals: [], proposal_total: 0, duplicates: [] }));
  parties.decide.mockResolvedValue(answer(null));
  relations.around.mockImplementation(async (id) => answer({ ...AROUND, center: party(id as 'khoi') }));
  relations.evidence.mockResolvedValue(answer(EVIDENCE));
  relations.family.mockResolvedValue(answer(FAMILY));
  relations.connection.mockResolvedValue(answer(CONNECTION));
  relations.clusters.mockResolvedValue(answer(GROUPED));
  relations.myself.mockResolvedValue(answer({ party: null }));
});

describe('around one', () => {
  it('draws whom they have to do with and says what each is to them', async () => {
    show('?around=khoi');
    const picture = await screen.findByRole('list', { name: 'Around Trần Minh Khôi' });
    expect(within(picture).getByRole('button', { name: /^Nguyễn Thị Lan, Person, Spouse, from 2009, 7 documents, in photos 2 times, also linked with/ })).toBeInTheDocument();
    expect(within(picture).getByRole('button', { name: /^Trần Thị Mai, Person, not confirmed yet, Relative, suggested/ })).toHaveAttribute('data-tentative');
    expect(within(picture).getByRole('button', { name: /^Phạm Quốc Đức, Person, Colleague, to 2019/ })).toBeInTheDocument();
    expect(screen.getByText(/^Linked with 19 people and organisations: 6 in the family, 2 through work, and 11 through documents\./)).toBeInTheDocument();
    expect(screen.getByText('7 more are not shown')).toBeInTheDocument();
  });

  it('shows the documents and the words behind a link', async () => {
    show('?around=khoi');
    await userEvent.click(await screen.findByRole('button', { name: /^Nguyễn Thị Lan/ }));
    expect(await screen.findByText('Họ và tên vợ: Nguyễn Thị Lan')).toBeInTheDocument();
    expect(relations.evidence).toHaveBeenCalledWith('khoi', 'lan', { limit: 6, reveal: false });
    expect(screen.getByRole('heading', { name: 'Both are in 9 documents' })).toBeInTheDocument();
    expect(screen.getByText('Trần Minh Khôi: Party B')).toBeInTheDocument();
    expect(url()).toBe('/relations?around=khoi&pick=lan');
    await userEvent.click(screen.getByRole('button', { name: 'Put in the middle' }));
    expect(url()).toBe('/relations?around=lan');
  });

  it('is told apart by kind and by what is only suggested', async () => {
    show('?around=khoi');
    await userEvent.click(await screen.findByRole('button', { name: /^Family/ }));
    await waitFor(() => expect(relations.around).toHaveBeenLastCalledWith('khoi', expect.objectContaining({ types: ['family'], suggested: true })));
    expect(url()).toBe('/relations?around=khoi&only=family');
  });

  it('can be read as a list', async () => {
    show('?around=khoi&as=list');
    const work = (await screen.findByRole('heading', { name: 'Work' })).closest('section') as HTMLElement;
    expect(within(work).getByRole('button', { name: /Sao Mai.*Trưởng phòng kỹ thuật, from 2015, 5 documents/ })).toBeInTheDocument();
    expect(screen.queryByRole('list', { name: /^Around/ })).not.toBeInTheDocument();
  });

  it('decides on what is only suggested', async () => {
    relations.evidence.mockResolvedValue(
      answer({ ...EVIDENCE, b: party('mai', true), facts: [{ ...EVIDENCE.facts[0], ...relation('aunt', { kind: 'proposed' }), related: 'mai' }] }),
    );
    show('?around=khoi&pick=mai');
    await userEvent.click(await screen.findByRole('button', { name: 'That is right' }));
    expect(parties.decide).toHaveBeenCalledWith(['fact-aunt'], true);
  });
});

it('draws a family by generation', async () => {
  show('?view=family&around=khoi');
  const tree = await screen.findByRole('list', { name: /Trần Minh Khôi/ });
  const names = within(tree).getAllByRole('button').map((b) => b.getAttribute('data-middle') && b.textContent);
  expect(names).toHaveLength(7);
  expect(names.filter(Boolean)).toEqual([expect.stringContaining('Trần Minh Khôi')]);
  expect(within(tree).getByRole('button', { name: /^Trần Minh An.*child of Trần Minh Khôi and Nguyễn Thị Lan/ })).toBeInTheDocument();
});

it('offers to say who somebody without a record is, instead of opening one', async () => {
  const rows = FAMILY.rows.map((row) => ({ ...row, people: row.people.map((p) => (p.party.id === FAMILY.center ? { ...p, party: party('khoi', true) } : p)) }));
  relations.family.mockResolvedValue(answer({ ...FAMILY, rows }));
  show('?view=family&around=khoi');
  expect(await screen.findByRole('button', { name: 'New record' })).toBeInTheDocument();
  expect(screen.queryByRole('link', { name: 'Open record' })).not.toBeInTheDocument();
});

describe('between two', () => {
  it('lists every way and leaves out whoever links everybody, unless asked', async () => {
    show('?view=between&around=duc&to=lan');
    const steps = (await screen.findAllByText('Công ty Cổ phần Giải pháp Sao Mai'))[0].closest('ol') as HTMLElement;
    expect(within(steps).getByText('Phạm Quốc Đức')).toBeInTheDocument();
    expect(within(steps).getByText('Nguyễn Thị Lan')).toBeInTheDocument();
    expect(screen.getByText(/Trần Minh Khôi/)).toBeInTheDocument();
    expect(relations.connection).toHaveBeenCalledWith('duc', 'lan', { include: undefined, suggested: true });
  });

  it('says how far it looked when there is none', async () => {
    relations.connection.mockResolvedValue(answer({ ways: [], max_steps: 4, left_out: [] }));
    show('?view=between&around=duc&to=lan');
    expect(await screen.findByText('Looked up to 4 steps away.')).toBeInTheDocument();
  });
});

describe('everybody', () => {
  it('starts with groups named by who is in them', async () => {
    show();
    expect(await screen.findAllByRole('button', { name: /Nguyễn Thị Lan và 15|Nguyễn Thị Lan and 15/ })).not.toHaveLength(0);
    expect(relations.clusters).toHaveBeenCalled();
  });

  it('leads to the user when nobody was picked', async () => {
    relations.myself.mockResolvedValue(answer({ party: party('khoi') }));
    show();
    await screen.findAllByRole('button', { name: /Nguyễn Thị Lan/ });
    await userEvent.click(screen.getByRole('radio', { name: 'Around one' }));
    expect(url()).toBe('/relations?around=khoi');
  });

  it('shows the people themselves while there are few', async () => {
    relations.clusters.mockResolvedValue(answer(EVERYBODY_FEW));
    show();
    expect(await screen.findByRole('button', { name: /^Phạm Quốc Đức/ })).toBeInTheDocument();
  });
});
