import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import '../../../test/test-utils';
import { partyService } from '../../../services/api';
import type { AccountServices, PartyCatalogue, PartyFact, PartyRecord, Recognised, Service } from '../../../types/generated';
import { ToastProvider } from '../../../ui';
import { copyText } from '../../../lib/copyText';
import { forgetCatalogue, useCatalogue } from '../catalogue';
import { PartyDrawer } from '../PartyDrawer';
import { forgetServices } from '../services';

vi.mock('../../../lib/copyText', () => ({ copyText: vi.fn(async () => undefined) }));
vi.mock('../../photos/RecordPhotos', () => ({ FaceAvatar: () => null, RecordPhotos: () => null }));
vi.mock('../../photos/usePhotoData', () => ({ useFaces: () => new Map() }));
vi.mock('../../../services/api', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  partyService: Object.fromEntries(
    ['catalogue', 'services', 'recognise', 'accountsOf', 'get', 'addFact', 'updateFact', 'deleteFact'].map((name) => [name, vi.fn()]),
  ),
}));

const m = vi.mocked(partyService);
const answer = <T,>(data: T) => ({ data }) as never;

const field = (key: string, shape: string, en: string, rest = {}) => ({
  key, kind: 'person', group: 'contact', shape, vi: en, en, hint: null, many: true, core: false, secret: false, ai: false, inverse: null, ...rest,
});
const CATALOGUE = {
  roles: [],
  groups: [{ key: 'contact', kind: 'person', vi: 'Liên hệ', en: 'Contact' }],
  fields: [
    field('phone', 'contact', 'Phone', { core: true }),
    field('messaging', 'account', 'Messaging', { core: true }),
    field('bank_account', 'account', 'Bank account', { secret: true }),
    field('account', 'account', 'Account with another service'),
  ],
} as unknown as PartyCatalogue;

const service = (key: string, name: string, category: string, rest: Partial<Service> = {}): Service => ({
  key, name, category, kinds: ['person'], common: true, generic: false, closed: false, icon: null, color: null, id: 'phone', also: [], hint: '',
  aliases: [], ...rest,
});
const SERVICES: AccountServices = {
  id_kinds: [
    { key: 'phone', vi: 'Số điện thoại', en: 'Phone number' },
    { key: 'handle', vi: 'Tên người dùng', en: 'User name' },
    { key: 'account_number', vi: 'Số tài khoản', en: 'Account number' },
  ],
  categories: [
    { key: 'messaging', vi: 'Nhắn tin', en: 'Messaging', icon: 'message-circle', field: 'messaging', secret: false },
    { key: 'bank', vi: 'Ngân hàng', en: 'Banks', icon: 'landmark', field: 'bank_account', secret: true },
    { key: 'power', vi: 'Điện', en: 'Electricity', icon: 'plug', field: 'account', secret: false },
  ],
  services: [
    service('zalo', 'Zalo', 'messaging', { icon: 'zalo', also: ['handle'] }),
    service('vietcombank', 'Vietcombank', 'bank', { id: 'account_number', aliases: ['vcb'] }),
    service('dien_luc', 'Điện lực', 'power', { common: false }),
    service('yahoo_messenger', 'Yahoo Messenger', 'messaging', { closed: true }),
    service('shop_page', 'Shop page', 'messaging', { kinds: ['organization'] }),
  ],
};

const AN = { id: 'p-1', kind: 'person' as const, name: 'Nguyễn Văn An' };
const fact = (id: string, key: string, rest: Partial<PartyFact>): PartyFact => ({
  id, party: AN, field: key, label: null, value: '', related: null, start: null, start_min: null, start_max: null, end: null, end_min: null,
  end_max: null, place: null, number: null, issuer: null, note: null, document: null, quote: null, service: null, identifier: null, url: null,
  details: null, logins: [], origin: 'user', status: 'accepted', masked: false, warning: null, created_at: '', updated_at: '', ...rest,
});
const PHONE = fact('f-phone', 'phone', { value: '0912345678' });
const ZALO = fact('f-zalo', 'messaging', {
  service: 'zalo', value: '0912345678', identifier: '0912345678', url: 'https://zalo.me/0912345678', details: { display_name: 'An Nguyễn', state: 'locked' },
});
const BANK = fact('f-bank', 'bank_account', {
  service: 'vietcombank', value: '•••• 6789', identifier: '•••• 6789', masked: true, warning: 'account_format',
  logins: [{ fact_id: 'f-phone', role: 'login', field: 'phone', value: '0912345678' }],
});
const FORUM = fact('f-forum', 'account', { issuer: 'Diễn đàn làng', value: 'an_nv' });
const record = (facts: PartyFact[]): PartyRecord => ({
  ...AN,
  life: { born: null, died: null, age: null, deceased: false, memorial_lunar: null, next_memorial: null },
  facts, incoming: [], hidden_incoming: 0, merged: [], document_count: 0, created_at: '', updated_at: '',
});
const NOTHING: Recognised = {
  service: null, field: null, id_kind: null, identifier: null, url: null, holder: null, display_name: null, amount: null, message: null, problem: null,
};

function Page() {
  const catalogue = useCatalogue();
  return catalogue ? <PartyDrawer catalogue={catalogue} /> : null;
}
async function open(facts: PartyFact[], tab = 'Accounts') {
  m.get.mockImplementation(async (_, reveal) =>
    answer(record(facts.map((f) => (reveal && f.masked ? { ...f, value: '0123456789', identifier: '0123456789', masked: false } : f)))),
  );
  render(
    <ToastProvider>
      <MemoryRouter initialEntries={['/people?party=p-1']}>
        <Page />
      </MemoryRouter>
    </ToastProvider>,
  );
  await userEvent.click(await screen.findByRole('tab', { name: new RegExp(`^${tab}`) }));
}
const startAdding = async () => {
  await userEvent.click(await screen.findByRole('button', { name: 'Add account' }));
  return screen.findByRole('dialog', { name: 'Add account' });
};
const find = (dialog: HTMLElement) => within(dialog).getByRole('searchbox', { name: 'Paste a link, or choose the service' });

beforeEach(() => {
  vi.clearAllMocks();
  forgetCatalogue();
  forgetServices();
  m.catalogue.mockResolvedValue(answer(CATALOGUE));
  m.services.mockResolvedValue(answer(SERVICES));
  m.accountsOf.mockResolvedValue(answer({ accounts: [], hidden: 0 }));
  m.recognise.mockResolvedValue(answer(NOTHING));
  m.addFact.mockResolvedValue(answer({}));
  m.updateFact.mockResolvedValue(answer({}));
});

describe('the list of accounts', () => {
  it('groups them by kind of service and says what is recorded of each', async () => {
    await open([PHONE, BANK, ZALO, FORUM]);
    const messaging = within(await screen.findByRole('region', { name: 'Messaging' }));
    expect(messaging.getByText('Zalo')).toBeInTheDocument();
    expect(messaging.getByText('Locked, An Nguyễn')).toBeInTheDocument();
    expect(messaging.getByRole('link', { name: '0912345678' })).toHaveAttribute('href', 'https://zalo.me/0912345678');
    const banks = within(screen.getByRole('region', { name: 'Banks' }));
    expect(banks.getByText('opens with 0912345678')).toBeInTheDocument();
    expect(banks.getByText(/other numbers or names/)).toBeInTheDocument();
    expect(within(screen.getByRole('region', { name: 'Other services' })).getByText('Diễn đàn làng')).toBeInTheDocument();
  });

  it('copies the whole number of an account that is shown masked', async () => {
    await open([BANK]);
    await userEvent.click(await screen.findByRole('button', { name: 'Copy Vietcombank' }));
    await waitFor(() => expect(copyText).toHaveBeenCalledWith('0123456789'));
    expect(await screen.findByText('Vietcombank copied')).toBeInTheDocument();
  });

  it('says what a lost phone number would take with it', async () => {
    m.accountsOf.mockResolvedValue(answer({ accounts: [{ account: ZALO, roles: ['login'], is_identifier: true }], hidden: 2 }));
    await open([PHONE, ZALO]);
    const lost = within(await screen.findByRole('region', { name: 'If this number or email is lost' }));
    expect(lost.getByText('0912345678')).toBeInTheDocument();
    expect(lost.getByText('Zalo')).toBeInTheDocument();
    expect(lost.getByText('2 more are hidden')).toBeInTheDocument();
    expect(m.accountsOf).toHaveBeenCalledWith('f-phone', false);
  });

  it('is one line among the other facts', async () => {
    await open([PHONE, ZALO, BANK], 'Overview');
    const summary = within(await screen.findByRole('region', { name: 'Accounts' }));
    expect(summary.getByText('Zalo, Vietcombank')).toBeInTheDocument();
    expect(screen.queryByText('•••• 6789')).not.toBeInTheDocument();
    await userEvent.click(summary.getByRole('button', { name: 'Show accounts' }));
    expect(await screen.findByText('•••• 6789')).toBeInTheDocument();
  });
});

describe('adding an account', () => {
  it('takes everything a pasted link says', async () => {
    m.recognise.mockResolvedValue(answer({ ...NOTHING, service: 'zalo', field: 'messaging', id_kind: 'phone', identifier: '0987654321' }));
    await open([PHONE]);
    const dialog = await startAdding();
    await userEvent.type(find(dialog), 'https://zalo.me/0987654321');
    await userEvent.click(await within(dialog).findByRole('button', { name: /Zalo.*0987654321/ }));
    expect(within(dialog).getByRole('textbox', { name: 'Phone number, user name' })).toHaveValue('0987654321');
    await userEvent.click(within(within(dialog).getByRole('group', { name: '0912345678' })).getByRole('checkbox', { name: 'Get back in' }));
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(m.addFact).toHaveBeenCalledWith('p-1', {
        field: 'account', service: 'zalo', value: '0987654321', logins: [{ fact_id: 'f-phone', role: 'recovery' }], details: {},
      }),
    );
  });

  it('finds a service without accents, by another name, and only those this record can have', async () => {
    await open([]);
    const dialog = await startAdding();
    const names = () => within(dialog).queryAllByRole('listitem').map((li) => li.textContent);
    expect(names()).toEqual(['Zalo', 'Vietcombank']);
    await userEvent.type(find(dialog), 'dien luc');
    expect(names()).toEqual(['Điện lực']);
    await userEvent.clear(find(dialog));
    await userEvent.type(find(dialog), 'VCB');
    expect(names()).toEqual(['Vietcombank']);
    await userEvent.clear(find(dialog));
    await userEvent.type(find(dialog), 'shop page');
    expect(names()).toEqual([]);
  });

  it('records a service Readur does not know by its name, and goes on with the next', async () => {
    await open([]);
    const dialog = await startAdding();
    await userEvent.type(find(dialog), 'Diễn đàn làng');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Another service: “Diễn đàn làng”' }));
    expect(within(dialog).getByRole('button', { name: 'Save' })).toBeDisabled();
    await userEvent.type(within(dialog).getByRole('textbox', { name: 'Number or user name' }), 'an_nv');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save and add another' }));
    await waitFor(() => expect(m.addFact).toHaveBeenCalledWith('p-1', { field: 'account', issuer: 'Diễn đàn làng', value: 'an_nv', details: {} }));
    expect(await within(dialog).findByRole('searchbox')).toHaveValue('');
  });

  it('says why a password is not kept', async () => {
    m.addFact.mockRejectedValue({ isAxiosError: true, response: { status: 400, data: { code: 'SECRET_REFUSED', error: 'no' } } });
    await open([]);
    const dialog = await startAdding();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Zalo' }));
    await userEvent.type(within(dialog).getByRole('textbox', { name: 'Phone number, user name' }), 'mk: abc123');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    expect(await within(dialog).findByText(/Readur does not store those/)).toBeInTheDocument();
  });

  it('keeps a short link and says it does not name anyone', async () => {
    const url = 'https://zaloapp.com/qr/p/abc';
    m.recognise.mockResolvedValue(answer({ ...NOTHING, service: 'zalo', url, problem: 'short_link' }));
    await open([]);
    const dialog = await startAdding();
    await userEvent.type(find(dialog), url);
    expect(await within(dialog).findByText(/does not say whose account/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole('button', { name: /^Zalo/ }));
    expect(within(dialog).getByRole('textbox', { name: 'Link' })).toHaveValue(url);
  });
});

describe('changing an account', () => {
  it('starts from the whole number and empties what was taken out', async () => {
    await open([{ ...BANK, details: { holder: 'NGUYEN VAN AN', vault_ref: 'KeePass' } }]);
    await userEvent.click(await screen.findByRole('button', { name: 'Edit Vietcombank' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit account' });
    expect(within(dialog).getByRole('textbox', { name: 'Account number' })).toHaveValue('0123456789');
    await userEvent.clear(within(dialog).getByRole('textbox', { name: 'Name of the holder' }));
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(m.updateFact).toHaveBeenCalled());
    const [id, sent] = m.updateFact.mock.calls[0];
    expect(id).toBe('f-bank');
    expect(sent).toMatchObject({ service: 'vietcombank', value: '0123456789', details: { holder: null, vault_ref: 'KeePass' } });
    expect(sent.logins).toEqual([{ fact_id: 'f-phone', role: 'login' }]);
  });

  it('shows every detail, also after another account was given up half way', async () => {
    await open([{ ...ZALO, details: { vault_ref: 'KeePass' } }]);
    const adding = await startAdding();
    await userEvent.click(within(adding).getByRole('button', { name: 'Vietcombank' }));
    await userEvent.click(within(adding).getByRole('button', { name: 'Cancel' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Edit Zalo' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit account' });
    expect(within(dialog).getByRole('textbox', { name: 'Where its password is kept' })).toHaveValue('KeePass');
  });

  it('keeps what was written when the service is changed', async () => {
    await open([FORUM]);
    await userEvent.click(await screen.findByRole('button', { name: 'Edit Diễn đàn làng' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit account' });
    await userEvent.click(within(dialog).getByRole('button', { name: 'Change' }));
    await userEvent.click(within(dialog).getByRole('button', { name: 'Zalo' }));
    expect(within(dialog).getByRole('textbox', { name: 'Phone number, user name' })).toHaveValue('an_nv');
  });
});

it('hands an account over from the list of all fields', async () => {
  await open([], 'Overview');
  await userEvent.click(await screen.findByRole('button', { name: 'Add information' }));
  const fields = await screen.findByRole('dialog', { name: 'Add information' });
  await userEvent.type(within(fields).getByRole('combobox'), 'Bank');
  await userEvent.click(await screen.findByRole('option', { name: 'Bank account (Contact)' }));
  const dialog = await screen.findByRole('dialog', { name: 'Add account' });
  await act(async () => undefined);
  expect(within(dialog).getAllByRole('listitem').map((li) => li.textContent)).toEqual(['Vietcombank']);
});
