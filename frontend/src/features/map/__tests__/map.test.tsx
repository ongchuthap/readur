import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import '../../../test/test-utils';
import { faceService, mapService, partyService, photoService } from '../../../services/api';
import type { MapPlace, PhotoCluster } from '../../../types/generated';
import { ToastProvider } from '../../../ui';
import { forgetCatalogue } from '../../parties/catalogue';
import { forgetMapConfig } from '../useMapConfig';
import { MapPage } from '../MapPage';
import { boundsOf, boundsParam, clusterPlaces, parseAt, toPixels } from '../places';

vi.mock('../../../services/api', async (importOriginal) => {
  const mocks = (names: string[]) => Object.fromEntries(names.map((name) => [name, vi.fn()]));
  return {
    ...(await importOriginal<object>()),
    mapService: mocks(['config', 'photos', 'places', 'search', 'pin', 'tile']),
    photoService: mocks(['list', 'get', 'image']),
    faceService: mocks(['image', 'groups']),
    partyService: mocks(['catalogue']),
  };
});

const map = vi.mocked(mapService);
const answer = <T,>(data: T) => ({ data }) as never;

const place = (fact_id: string, name: string, lat: number, lon: number, rest: Partial<MapPlace> = {}): MapPlace => ({
  fact_id, party: { id: `p-${name}`, kind: 'person', name }, field: 'address.current', address: `Phố ${name}`,
  start: null, end: null, lat, lon, precision: 'town', pinned: false, ...rest,
});
const AN = place('f-1', 'An', 21.03, 105.85);
const BINH = place('f-2', 'Bình', 21.0301, 105.8501);
const FIRM = place('f-3', 'Ánh Dương', 10.78, 106.7, { party: { id: 'o-1', kind: 'organization', name: 'Ánh Dương' } });
const CLUSTER: PhotoCluster = { lat: 16.05, lon: 108.2, count: 4, cover_id: 'ph-1', west: 108.1, south: 16, east: 108.3, north: 16.1 };

describe('placing pins', () => {
  it('knows where a position is on the drawn world', () => {
    expect(toPixels({ lat: 0, lon: 0 }, 0)).toEqual([128, 128]);
    const [x, y] = toPixels({ lat: 21.03, lon: 105.85 }, 10);
    expect([Math.floor(x / 256), Math.floor(y / 256)]).toEqual([813, 450]);
  });

  it('puts what would lie over each other under one pin, until there is room', () => {
    const together = clusterPlaces([AN, BINH, FIRM], 10);
    expect(together.map((c) => c.places.map((p) => p.fact_id))).toEqual([['f-1', 'f-2'], ['f-3']]);
    expect(together.map((c) => c.kind)).toEqual(['person', 'organization']);
    expect(clusterPlaces([AN, BINH, FIRM], 2).map((c) => c.kind)).toEqual([null]);
    expect(clusterPlaces([AN, BINH, FIRM], 21)).toHaveLength(3);
  });

  it('reads and writes parts of the world', () => {
    expect(boundsOf([AN, FIRM], [CLUSTER])).toEqual({ west: 105.85, south: 10.78, east: 108.3, north: 21.03 });
    expect(boundsOf([])).toBeNull();
    expect(boundsParam({ west: -180, south: 10, east: 106, north: 21 })).toBe('-180.000000,9.999980,106.000020,21.000020');
    expect(parseAt('21.03,105.85,12')).toEqual({ center: { lat: 21.03, lon: 105.85 }, zoom: 12 });
    for (const wrong of [null, '', '21,105', 'a,b,c', '91,0,3', '0,181,3']) expect(parseAt(wrong)).toBeNull();
  });
});

let where = '';
function Where() {
  const { pathname, search } = useLocation();
  where = pathname + search;
  return null;
}

const open = (path = '/map') =>
  render(
    <MemoryRouter initialEntries={[path]}>
      <ToastProvider>
        <Where />
        <Routes>
          <Route path="/map" element={<MapPage />} />
          <Route path="*" element={null} />
        </Routes>
      </ToastProvider>
    </MemoryRouter>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  forgetCatalogue();
  forgetMapConfig();
  // jsdom lays nothing out; the map needs a size to know what is on screen.
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  map.config.mockResolvedValue(answer({ background: false, attribution: '', max_zoom: 19, geocoder: false }));
  map.places.mockResolvedValue(
    answer({
      places: [AN, FIRM],
      unplaced: [{ fact_id: 'f-9', party: { id: 'p-9', kind: 'person', name: 'Cúc' }, field: 'birth.place', address: 'làng Hạ, xứ Đông' }],
    }),
  );
  map.photos.mockResolvedValue(answer([CLUSTER]));
  map.search.mockResolvedValue(
    answer([{ label: 'Sa Pa, Lào Cai', name: 'Sa Pa', region: 'Lào Cai', country: 'VN', lat: 22.33, lon: 103.84 }]),
  );
  map.pin.mockResolvedValue(answer(null));
  vi.mocked(photoService.list).mockResolvedValue(
    answer({
      photos: [
        {
          id: 'ph-1', name: 'beach.jpg', taken_at: '2026-05-12T09:30:00', width: 4, height: 3, lat: 16.05, lon: 108.2,
          place: 'Hải Châu, Đà Nẵng', favorite: false, status: 'done',
        },
      ],
      next: null,
    }),
  );
  vi.mocked(photoService.image).mockResolvedValue('blob:x');
  vi.mocked(faceService.groups).mockResolvedValue(answer({ groups: [], total: 0 }));
  vi.mocked(partyService.catalogue).mockResolvedValue(
    answer({
      roles: [], groups: [],
      fields: [{ key: 'address.current', kind: 'person', group: 'g', shape: 'text', vi: 'Nơi ở hiện tại', en: 'Current address' }],
    }),
  );
});

describe('the map', () => {
  it('shows photos and addresses, and lists the addresses it cannot place', async () => {
    open();
    expect(await screen.findByRole('button', { name: '4 photos taken here' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'An, Phố An' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Ánh Dương, Phố Ánh Dương' })).toBeInTheDocument();
    const lost = screen.getByRole('region', { name: 'Not on the map' });
    expect(within(lost).getByText('làng Hạ, xứ Đông')).toBeInTheDocument();
    // The address of the page says what is on screen.
    await waitFor(() => expect(where).toMatch(/^\/map\?at=/));
  });

  it('shows the photos taken at a place, and opens them in the library', async () => {
    open();
    await userEvent.click(await screen.findByRole('button', { name: '4 photos taken here' }));
    const here = screen.getByRole('region', { name: 'What is here' });
    expect(within(here).getByRole('heading', { name: '4 photos' })).toBeInTheDocument();
    expect(await within(here).findByRole('button', { name: /beach\.jpg/ })).toBeInTheDocument();
    expect(photoService.list).toHaveBeenLastCalledWith(
      expect.objectContaining({ bounds: '108.099980,15.999980,108.300020,16.100020' }),
      expect.anything(),
    );
    await userEvent.click(within(here).getByRole('button', { name: 'Open in Photos' }));
    expect(where).toBe('/photos?bounds=108.099980%2C15.999980%2C108.300020%2C16.100020');
  });

  it('says who lives somewhere, how sure that is, and moves the pin', async () => {
    open();
    await userEvent.click(await screen.findByRole('button', { name: 'An, Phố An' }));
    const here = screen.getByRole('region', { name: 'What is here' });
    expect(within(here).getByRole('link', { name: 'An' })).toHaveAttribute('href', '/people?party=p-An');
    expect(within(here).getByText('Current address')).toBeInTheDocument();
    expect(within(here).getByText('About here: the middle of the commune or town')).toBeInTheDocument();

    await userEvent.click(within(here).getByRole('button', { name: 'Set the exact place' }));
    const dialog = await screen.findByRole('dialog', { name: 'Phố An' });
    await userEvent.type(within(dialog).getByRole('searchbox'), 'sa pa');
    await userEvent.click(await within(dialog).findByRole('button', { name: 'Sa Pa, Lào Cai' }));
    expect(within(dialog).getByRole('status')).toHaveTextContent('22.33000, 103.84000');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(map.pin).toHaveBeenCalledWith('Phố An', { lat: 22.33, lon: 103.84 }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('puts an address it did not know where it belongs', async () => {
    open();
    await userEvent.click(await screen.findByRole('button', { name: 'Put it on the map' }));
    const dialog = await screen.findByRole('dialog', { name: 'làng Hạ, xứ Đông' });
    expect(within(dialog).getByRole('button', { name: 'Save' })).toBeDisabled();
    await userEvent.type(within(dialog).getByRole('searchbox'), 'sa pa');
    await userEvent.click(await within(dialog).findByRole('button', { name: 'Sa Pa, Lào Cai' }));
    await userEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(map.pin).toHaveBeenCalledWith('làng Hạ, xứ Đông', { lat: 22.33, lon: 103.84 }));
  });

  it('asks the server elsewhere for an address only when told to', async () => {
    map.config.mockResolvedValue(answer({ background: false, attribution: '', max_zoom: 19, geocoder: true }));
    open();
    await userEvent.type(await screen.findByRole('searchbox', { name: 'Find a place' }), '12 Phố Huế, Hà Nội');
    const online = await screen.findByRole('button', { name: 'Find the exact address online' });
    expect(map.search.mock.calls).toEqual([['12 Phố Huế, Hà Nội', false]]);
    map.search.mockResolvedValue(
      answer([{ label: '12 Phố Huế, Hà Nội', name: '12 Phố Huế, Hà Nội', region: null, country: '', lat: 21.01, lon: 105.85 }]),
    );
    await userEvent.click(online);
    expect(await screen.findByRole('button', { name: '12 Phố Huế, Hà Nội' })).toBeInTheDocument();
    expect(map.search).toHaveBeenLastCalledWith('12 Phố Huế, Hà Nội', true);
  });

  it('leaves the address alone once another page is being opened', async () => {
    open();
    await waitFor(() => expect(where).toMatch(/^\/map\?at=/));
    const before = where;
    const here = window.location.pathname;
    window.history.replaceState({}, '', '/photos');
    await userEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
    await act(() => new Promise((done) => setTimeout(done, 400)));
    window.history.replaceState({}, '', here);
    expect(where).toBe(before);
  });

  it('hides a layer, and keeps that in the address', async () => {
    open();
    await userEvent.click(await screen.findByRole('button', { name: 'Photos' }));
    expect(screen.queryByRole('button', { name: '4 photos taken here' })).toBeNull();
    expect(screen.getByRole('button', { name: 'An, Phố An' })).toBeInTheDocument();
    expect(where).toContain('off=photos');
  });

  it('keeps to one record', async () => {
    open('/map?party=p-An');
    await screen.findByRole('button', { name: 'An, Phố An' });
    expect(map.places).toHaveBeenCalledWith({ party_id: 'p-An' });
    expect(map.photos).toHaveBeenCalledWith(expect.objectContaining({ party_id: 'p-An' }), expect.anything());
  });

  it('works without a background', async () => {
    open();
    expect(await screen.findByText(/MAP_TILE_URL/)).toBeInTheDocument();
    await act(async () => undefined);
    expect(map.tile).not.toHaveBeenCalled();
  });
});
