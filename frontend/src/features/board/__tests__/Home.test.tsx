import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const m = vi.hoisted(() => ({
  documentService: { listWithPagination: vi.fn(), getFailedOcrDocuments: vi.fn(), getThumbnail: vi.fn(), getPagePicture: vi.fn() },
  queueService: { getStats: vi.fn(), getOcrStatus: vi.fn() },
  sourceService: { getArrivals: vi.fn(), list: vi.fn() },
  partyService: { review: vi.fn(), dates: vi.fn(), list: vi.fn(), catalogue: vi.fn() },
  photoService: { status: vi.fn() },
  faceService: { groups: vi.fn(), image: vi.fn() },
}));

vi.mock('../../../services/api', () => ({ default: {}, api: {}, ...m }));

import Home, { HomePage } from '../index';
import { isLit, markLit } from '../litStore';
import { doc, lane, renderPage, resetBoardState, review, seenUpToNow, summary, upcoming } from './homeTestUtils';
import type { UserRole } from '../../../types/generated';

const STATS = { pending: 12, processing: 4, completed_today: 41, oldest_pending_minutes: 130 };
const CATALOGUE = { roles: [], groups: [], fields: [] };

let lanes: unknown;

function serve() {
  lanes = [lane('upload', [3, 2, 0, 4, 1, 0, 0, 2, 5, 1, 0, 3, 2, 6], { name: 'Uploads' }), lane('watch', [0], { name: 'Watch folder' })];
  m.documentService.listWithPagination.mockResolvedValue({
    data: { documents: [doc('d1'), doc('d2')], pagination: { total: 2 } },
  });
  m.documentService.getFailedOcrDocuments.mockResolvedValue({ data: { documents: [], pagination: { total: 0 } } });
  m.documentService.getThumbnail.mockRejectedValue(new Error('none'));
  m.documentService.getPagePicture.mockRejectedValue(new Error('none'));
  m.queueService.getStats.mockResolvedValue({ data: STATS });
  m.queueService.getOcrStatus.mockResolvedValue({ data: { is_paused: false, status: 'running' } });
  m.sourceService.list.mockResolvedValue({ data: [] });
  m.sourceService.getArrivals.mockImplementation(() => (lanes instanceof Error ? Promise.reject(lanes) : Promise.resolve({ data: lanes })));
  m.partyService.review.mockResolvedValue({ data: review() });
  m.partyService.dates.mockResolvedValue({ data: [] });
  m.partyService.list.mockResolvedValue({ data: { parties: [], total: 0 } });
  m.partyService.catalogue.mockResolvedValue({ data: CATALOGUE });
  m.faceService.groups.mockResolvedValue({ data: { groups: [], total: 0 } });
}

const region = (name: string) => screen.getByRole('region', { name });
const line = () => screen.getByRole('group', { name: 'Summary' });
const loc = () => screen.getByRole('status', { name: 'location', hidden: true }).textContent;
const rows = (name: string) => within(region(name)).getAllByRole('link');

async function renderHome(role: UserRole = 'admin') {
  const view = renderPage(<Home />, role);
  await screen.findByText('d1');
  return view;
}

const tick = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));

beforeEach(() => {
  resetBoardState();
  seenUpToNow();
  vi.clearAllMocks();
  serve();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('Home', () => {
  it('is exported for the route both as default and as HomePage', () => {
    expect(HomePage).toBe(Home);
  });

  it('is headed by today, and by the next day after midnight', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: new Date('2026-12-24T23:59:30') });
    await renderHome();
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Thursday, December 24');
    await tick(61_000);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Friday, December 25');
  });

  it('puts the newest things first, then what to decide, what is coming up and who turns up a lot', async () => {
    await renderHome();
    const order = ['Latest', 'For you to decide', 'Coming up', 'Often lately'].map(region);
    for (let i = 1; i < order.length; i += 1) {
      expect(order[i - 1].compareDocumentPosition(order[i]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    }
  });

  it('shows loading placeholders before anything has arrived', () => {
    const never = new Promise(() => {});
    for (const service of Object.values(m)) for (const call of Object.values(service)) call.mockReturnValue(never);
    renderPage(<Home />);
    expect(screen.getAllByRole('status', { name: 'Loading' })).toHaveLength(4);
  });
});

describe('Summary line', () => {
  it('says what came in today and what is being read, with a way there', async () => {
    await renderHome();
    expect(await within(line()).findByText(/6 new today\./)).toBeInTheDocument();
    expect(await within(line()).findByRole('link', { name: '16 being read.' })).toHaveAttribute('href', '/intake');
  });

  it('counts the week on a day without arrivals, and says when the week is empty', async () => {
    lanes = [lane('upload', [2, 3, 0], { name: 'Uploads' })];
    const view = await renderHome();
    expect(await within(line()).findByText(/5 new this week\./)).toBeInTheDocument();
    view.unmount();
    lanes = [lane('upload', [4, 0, 0, 0, 0, 0, 0, 0], { name: 'Uploads' })];
    await renderHome();
    expect(await within(line()).findByText(/Nothing new this week\./)).toBeInTheDocument();
  });

  it('says nothing about a queue at rest, or one this user cannot see', async () => {
    m.queueService.getStats.mockResolvedValue({ data: { pending_count: 0, processing_count: 0 } });
    const view = await renderHome();
    await within(line()).findByText(/new today/);
    expect(within(line()).queryByRole('link')).not.toBeInTheDocument();
    view.unmount();
    m.queueService.getStats.mockRejectedValue({ response: { status: 403 } });
    await renderHome('user');
    await within(line()).findByText(/new today/);
    expect(within(line()).queryByRole('link')).not.toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('says when reading is paused with documents waiting', async () => {
    m.queueService.getOcrStatus.mockResolvedValue({ data: { is_paused: true } });
    await renderHome();
    expect(await within(line()).findByRole('link', { name: '16 wait, reading is paused.' })).toBeInTheDocument();
  });

  it('refreshes every 15 seconds', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await renderHome();
    await within(line()).findByText('16 being read.');
    m.queueService.getStats.mockResolvedValue({ data: { ...STATS, pending: 9 } });
    await tick(15_000);
    expect(await within(line()).findByText('13 being read.')).toBeInTheDocument();
  });
});

describe('For you to decide', () => {
  const NAME = 'For you to decide';

  it('says when nothing waits', async () => {
    await renderHome();
    expect(await within(region(NAME)).findByText('Nothing waits for you.')).toBeInTheDocument();
  });

  it('names what waits, says how many in all, and leads to where it is settled', async () => {
    m.documentService.getFailedOcrDocuments.mockResolvedValue({
      data: { documents: [{ id: 'f1', filename: 'a.pdf', ocr_failure_reason: 'ocr_memory_limit' }], pagination: { total: 3 } },
    });
    m.partyService.review.mockImplementation((kind: string) =>
      Promise.resolve({
        data:
          kind === 'person'
            ? review({
                mention_total: 9,
                mentions: [
                  {
                    kind: 'person',
                    name: 'Mai',
                    document_count: 4,
                    last_seen: '',
                    candidates: [{ id: 'p2', kind: 'person', name: 'Nguyễn Thị Mai' }],
                  },
                ] as never,
              })
            : review(),
      }),
    );
    await renderHome();
    await within(region(NAME)).findByText('Who is “Mai”?');
    expect(within(region(NAME)).getByText('In 4 documents, perhaps Nguyễn Thị Mai')).toBeInTheDocument();
    expect(within(region(NAME)).getByText('10')).toBeInTheDocument();
    expect(rows(NAME).map((a) => a.getAttribute('href'))).toEqual(['/intake?section=attention', '/contacts/review']);
  });

  it('shows an error with Retry that recovers, and keeps what did load', async () => {
    const user = userEvent.setup();
    m.partyService.review.mockRejectedValue(new Error('boom'));
    lanes = [lane('s1', [1], { name: 'Broken share', status: 'error' })];
    await renderHome();
    const alert = await within(region(NAME)).findByRole('alert');
    expect(await within(region(NAME)).findByText('Broken share cannot be read')).toBeInTheDocument();
    m.partyService.review.mockResolvedValue({ data: review() });
    await user.click(within(alert).getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(within(region(NAME)).queryByRole('alert')).not.toBeInTheDocument());
  });
});

describe('Coming up', () => {
  it('merges the dates of people and organisations by day, four at most', async () => {
    m.partyService.dates.mockImplementation((kind: string) =>
      Promise.resolve({
        data:
          kind === 'person'
            ? [upcoming(), upcoming({ fact_id: 'f3', date: '2027-04-01', party: { id: 'p3', kind: 'person', name: 'C' } })]
            : ['2027-01-02', '2027-05-01', '2027-06-01'].map((date, i) =>
                upcoming({ fact_id: `o${i}`, date, kind: 'anniversary', party: { id: `o${i}`, kind: 'organization', name: `Org ${i}` } }),
              ),
      }),
    );
    await renderHome();
    await within(region('Coming up')).findByText('Trần Minh Khôi');
    expect(
      within(region('Coming up'))
        .getAllByRole('listitem')
        .map((li) => li.querySelector('time')?.getAttribute('datetime')),
    ).toEqual(['2027-01-02', '2027-03-14', '2027-04-01', '2027-05-01']);
    expect(within(region('Coming up')).getAllByText('Birthday, turns 42')[0]).toBeInTheDocument();
    expect(within(region('Coming up')).getByRole('link', { name: /Trần Minh Khôi/ })).toHaveAttribute('href', '/people?party=p1');
    expect(within(region('Coming up')).getByRole('link', { name: /Org 0/ })).toHaveAttribute('href', '/organizations?party=o0');
  });

  it('says when there are none, and offers Retry when they cannot be loaded', async () => {
    const user = userEvent.setup();
    m.partyService.dates.mockRejectedValue(new Error('boom'));
    await renderHome();
    const alert = await within(region('Coming up')).findByRole('alert');
    m.partyService.dates.mockResolvedValue({ data: [] });
    await user.click(within(alert).getByRole('button', { name: 'Retry' }));
    expect(await within(region('Coming up')).findByText(/No birthdays/)).toBeInTheDocument();
  });
});

describe('Often lately', () => {
  it('asks for the records of recent documents and links to them', async () => {
    m.partyService.list.mockResolvedValue({ data: { parties: [summary()], total: 1 } });
    await renderHome();
    expect(await within(region('Often lately')).findByText('Teacher, 3 documents')).toBeInTheDocument();
    expect(m.partyService.list).toHaveBeenCalledWith({ order: 'recent', limit: 4 });
    expect(within(region('Often lately')).getByRole('link', { name: /Lê Thu Hà/ })).toHaveAttribute('href', '/people?party=p1');
  });

  it('says how the list fills when it is empty', async () => {
    await renderHome();
    expect(await within(region('Often lately')).findByText(/once documents name them/)).toBeInTheDocument();
  });
});

describe('Latest', () => {
  const cards = () => within(screen.getByRole('list', { name: 'Latest' })).getAllByRole('listitem');
  const card = (name: string) => cards().find((c) => within(c).queryByRole('link', { name: new RegExp(name) }))!;

  it('shows the newest things with who and when, and opens them over this page', async () => {
    m.documentService.listWithPagination.mockResolvedValue({
      data: {
        documents: [
          doc('d1', { glance: { document_type: 'Invoice', correspondent: 'Hoa Lâm Power', document_date: '2025-11-30', is_photo: false } }),
          doc('d2', {
            mime_type: 'image/jpeg',
            glance: { is_photo: true, width: 3000, height: 2000, taken_at: '2025-09-19T06:00:00', place: 'Sa Pa' },
          }),
          doc('d3'),
        ],
        pagination: { total: 3 },
      },
    });
    await renderHome();
    expect(within(card('d1')).getByText('Hoa Lâm Power, Nov 30, 2025')).toBeInTheDocument();
    expect(within(card('d2')).getByText('Sep 19, 2025, Sa Pa')).toBeInTheDocument();
    expect(within(card('d3')).getByText(/^PDF, /)).toBeInTheDocument();
    expect(card('d2')).toHaveAttribute('data-kind', 'photo');
    expect(within(card('d1')).getByRole('link')).toHaveAttribute('href', '/home?document=d1');
    expect(m.documentService.listWithPagination).toHaveBeenCalledWith(12, 0);
  });

  it('shows how far reading has come, and says nothing of a photo without words', async () => {
    m.documentService.listWithPagination.mockResolvedValue({
      data: {
        documents: [
          doc('d1', { ocr_status: 'processing', ocr_progress_current: 3, ocr_progress_total: 14 }),
          doc('d2', { ocr_status: 'failed', glance: { is_photo: true } }),
          doc('d3', { ocr_status: 'failed' }),
        ],
        pagination: { total: 3 },
      },
    });
    await renderHome();
    expect(within(card('d1')).getByText('OCR 3/14')).toBeInTheDocument();
    expect(within(card('d2')).queryByText('Failed')).not.toBeInTheDocument();
    expect(within(card('d3')).getByText('Failed')).toBeInTheDocument();
  });

  it('marks new items and clears the mark when one is opened', async () => {
    markLit('document', 'd1', 'new');
    const user = userEvent.setup();
    await renderHome();
    expect(within(card('d1')).getByText('New')).toBeInTheDocument();
    expect(within(card('d2')).queryByText('New')).not.toBeInTheDocument();
    await user.click(within(card('d1')).getByRole('link'));
    expect(loc()).toBe('/home?document=d1');
    expect(isLit('document', 'd1')).toBe(false);
  });

  it("on a first visit, marks the last day's arrivals as new", async () => {
    resetBoardState();
    m.documentService.listWithPagination.mockResolvedValue({
      data: { documents: [doc('d1'), doc('old', { created_at: '2026-01-01T00:00:00Z' })], pagination: { total: 2 } },
    });
    await renderHome();
    await waitFor(() => expect(within(card('d1')).getByText('New')).toBeInTheDocument());
    expect(within(card('old')).queryByText('New')).not.toBeInTheDocument();
  });

  it('polls every 15 seconds and marks new documents and changed ones', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await renderHome();
    m.documentService.listWithPagination.mockResolvedValue({
      data: {
        documents: [doc('d3', { created_at: new Date().toISOString() }), doc('d1'), doc('d2', { ocr_status: 'failed' })],
        pagination: { total: 3 },
      },
    });
    await tick(15_000);
    await screen.findByText('d3');
    expect(within(card('d3')).getByText('New')).toBeInTheDocument();
    expect(within(card('d2')).getByText('Changed')).toBeInTheDocument();
  });

  it('does not poll while the tab is hidden', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await renderHome();
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    await tick(45_000);
    expect(m.documentService.listWithPagination).toHaveBeenCalledTimes(1);
  });

  it('offers both ways to start when the library is empty', async () => {
    m.documentService.listWithPagination.mockResolvedValue({ data: { documents: [], pagination: { total: 0 } } });
    renderPage(<Home />);
    const latest = await screen.findByRole('region', { name: 'Latest' });
    expect(await within(latest).findByText('No documents yet')).toBeInTheDocument();
    expect(within(latest).getByRole('link', { name: 'Upload' })).toHaveAttribute('href', '/intake?section=upload');
    expect(within(latest).getByRole('link', { name: 'Connect a source' })).toHaveAttribute('href', '/sources?section=connections&new=1');
  });

  it('shows an error with Retry that recovers, and keeps the rest of the page', async () => {
    const user = userEvent.setup();
    m.documentService.listWithPagination.mockRejectedValue(new Error('boom'));
    renderPage(<Home />);
    const alert = await within(await screen.findByRole('region', { name: 'Latest' })).findByRole('alert');
    expect(alert).toHaveTextContent('Recent documents could not be loaded.');
    expect(await within(line()).findByText(/new today/)).toBeInTheDocument();
    serve();
    await user.click(within(alert).getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('d1')).toBeInTheDocument();
  });

  it('keeps the items and shows the error when a refresh fails', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await renderHome();
    m.documentService.listWithPagination.mockRejectedValue(new Error('boom'));
    await tick(15_000);
    expect(await within(region('Latest')).findByRole('alert')).toBeInTheDocument();
    expect(screen.getByText('d1')).toBeInTheDocument();
  });
});
