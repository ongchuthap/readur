import type { ReactNode } from 'react';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import '../../../test/test-utils';
import { documentService, faceService, partyService, photoService } from '../../../services/api';
import type { FaceGroup, Photo, PhotoDetail, PhotoStatus } from '../../../types/generated';
import { ToastProvider } from '../../../ui';
import { PhotosPage } from '../PhotosPage';
import { largePictures, smallPictures } from '../Picture';

vi.mock('../../../services/api', async (importOriginal) => {
  const mocks = (names: string[]) => Object.fromEntries(names.map((name) => [name, vi.fn()]));
  return {
    ...(await importOriginal<object>()),
    documentService: mocks(['upload', 'bulkDelete', 'download']),
    partyService: mocks(['get', 'list', 'create']),
    photoService: mocks(['list', 'months', 'albums', 'status', 'get', 'change', 'image']),
    faceService: mocks([
      'groups', 'change', 'faces', 'merge', 'markDistinct', 'questions', 'move', 'setEnabled', 'forgetAll', 'image',
    ]),
  };
});

const [photos, faces] = [vi.mocked(photoService), vi.mocked(faceService)];
const answer = <T,>(data: T) => ({ data }) as never;

const photo = (id: string, name: string, taken_at: string, rest: Partial<Photo> = {}): Photo => ({
  id, name, taken_at, width: 400, height: 300, lat: null, lon: null, place: null, favorite: false, status: 'done', ...rest,
});
const LAKE = photo('ph-1', 'lake.jpg', '2026-05-12T09:30:00', { lat: 21.03, lon: 105.85, place: 'Hoàn Kiếm, Hà Nội' });
const PARTY = photo('ph-2', 'party.jpg', '2026-05-02T20:00:00', { favorite: true });
const OLD = photo('ph-3', 'old.jpg', '2019-01-20T08:00:00');
const AN = { id: 'p-1', kind: 'person' as const, name: 'Nguyễn Văn An' };
const group = (id: string, photo_count: number, person: FaceGroup['person'] = null): FaceGroup => ({
  id, person, hidden: false, photo_count, cover_face_id: `face-${id}`,
});
const detail = (of: Photo, rest: Partial<PhotoDetail> = {}): PhotoDetail => ({
  ...of, is_photo: true, taken_from: 'exif', location_from: of.lat === null ? null : 'exif', country: 'VN', camera: 'Apple iPhone 15 Pro',
  details: { exposure: '1/250 s', aperture: 1.8, iso: 100 }, file_size: 2_500_000, mime_type: 'image/jpeg', summary: null, error: null,
  faces: [], faces_read: true, ...rest,
});
const STATUS: PhotoStatus = {
  photos: 3, papers: 0, located: 1, favorites: 1, waiting: 0, failed: 0, faces_waiting: 0, faces: 4, faces_installed: true, faces_enabled: true,
};

let where = '';
function Where() {
  const { pathname, search } = useLocation();
  where = pathname + search;
  return null;
}

const open = (path: string, page: ReactNode = <PhotosPage />) =>
  render(
    <MemoryRouter initialEntries={[path]}>
      <ToastProvider>
        <Where />
        <Routes>
          <Route path="/photos" element={page} />
          <Route path="*" element={null} />
        </Routes>
      </ToastProvider>
    </MemoryRouter>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  smallPictures.reset();
  largePictures.reset();
  URL.revokeObjectURL = vi.fn();
  photos.list.mockResolvedValue(answer({ photos: [LAKE, PARTY, OLD], next: null }));
  photos.status.mockResolvedValue(answer(STATUS));
  photos.albums.mockResolvedValue(answer([{ id: 'al-1', name: 'Tết 2026', count: 2, cover_id: 'ph-1' }]));
  photos.months.mockResolvedValue(
    answer([{ year: 2026, month: 5, count: 2, cover_id: 'ph-1' }, { year: 2019, month: 1, count: 1, cover_id: 'ph-3' }]),
  );
  photos.get.mockImplementation(async (id) => answer(detail([LAKE, PARTY, OLD].find((p) => p.id === id) as Photo)));
  photos.change.mockResolvedValue(answer(1));
  photos.image.mockImplementation(async (id, size) => `blob:${id}-${size}`);
  faces.image.mockImplementation(async (id) => `blob:${id}`);
  faces.groups.mockResolvedValue(answer({ groups: [group('g-1', 5, AN), group('g-2', 3), group('g-3', 1)], total: 3 }));
  faces.questions.mockResolvedValue(answer([]));
  for (const change of [faces.change, faces.merge, faces.markDistinct, faces.move, faces.setEnabled, faces.forgetAll]) {
    vi.mocked(change).mockResolvedValue(answer({}));
  }
  vi.mocked(partyService.list).mockResolvedValue(answer({ parties: [AN], total: 1 }));
  vi.mocked(partyService.get).mockResolvedValue(answer({ id: 'o-1', kind: 'organization', name: 'Công ty Ánh Dương' }));
});

describe('the photo library', () => {
  it('shows photos under their months, with where they were taken', async () => {
    open('/photos');
    const may = await screen.findByRole('region', { name: /May 2026/ });
    expect(within(may).getByText('Hoàn Kiếm, Hà Nội')).toBeInTheDocument();
    expect(within(may).getByRole('button', { name: /lake\.jpg/ })).toBeInTheDocument();
    expect(within(may).getByRole('button', { name: /party\.jpg.*Favourite/ })).toBeInTheDocument();
    expect(within(screen.getByRole('region', { name: /January 2019/ })).getByRole('button', { name: /old\.jpg/ })).toBeInTheDocument();
    expect(screen.getByText('3 photos')).toBeInTheDocument();
  });

  it('opens a photo with what the camera wrote, and steps to the next', async () => {
    open('/photos');
    await userEvent.click(await screen.findByRole('button', { name: /lake\.jpg/ }));
    const viewer = await screen.findByRole('dialog', { name: 'lake.jpg' });
    expect(await within(viewer).findByText('Apple iPhone 15 Pro')).toBeInTheDocument();
    expect(within(viewer).getByText('1/250 s · ƒ/1.8 · ISO 100')).toBeInTheDocument();
    expect(within(viewer).getByRole('link', { name: 'Show on the map' })).toHaveAttribute('href', '/map?at=21.03,105.85,15');
    await waitFor(() => expect(within(viewer).getByRole('img', { name: /lake\.jpg/ })).toHaveAttribute('src', 'blob:ph-1-large'));
    expect(where).toContain('photo=ph-1');

    await userEvent.keyboard('{ArrowRight}');
    expect(await screen.findByRole('dialog', { name: 'party.jpg' })).toBeInTheDocument();
    expect(where).toContain('photo=ph-2');
  });

  it('marks several at once', async () => {
    open('/photos');
    await userEvent.click(await screen.findByRole('checkbox', { name: 'Select lake.jpg' }));
    // Once one is selected, pressing a photo selects it.
    await userEvent.click(screen.getByRole('button', { name: /old\.jpg/ }));
    expect(screen.queryByRole('dialog')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Favourite' }));
    await waitFor(() => expect(photos.change).toHaveBeenCalledWith({ ids: ['ph-1', 'ph-3'], favorite: true }));
  });

  it('keeps what the address names, and lets go of it', async () => {
    open('/photos?person=o-1&bounds=105,20,106,22&until=2026-05-31');
    await waitFor(() =>
      expect(photos.list).toHaveBeenCalledWith(
        expect.objectContaining({ party_id: 'o-1', bounds: '105,20,106,22', to: '2026-05-31' }),
        expect.anything(),
      ),
    );
    expect(await screen.findByText('Công ty Ánh Dương')).toBeInTheDocument();
    expect(screen.getByText('In one place on the map')).toBeInTheDocument();
  });

  it('goes to a month from the overview', async () => {
    open('/photos');
    await userEvent.click(await screen.findByRole('radio', { name: 'Months' }));
    await userEvent.click(await screen.findByRole('button', { name: /January 2019/ }));
    expect(where).toBe('/photos?until=2019-01-31');
  });

  it('says so when nothing matches', async () => {
    photos.list.mockResolvedValue(answer({ photos: [], next: null }));
    open('/photos?q=xyz');
    expect(await screen.findByText('No photo matches')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Show all photos' }));
    expect(where).toBe('/photos');
    expect(await screen.findByText('No photos yet')).toBeInTheDocument();
  });

  it('adds photos, going on past one that fails', async () => {
    vi.mocked(documentService.upload).mockImplementation(async (file: File) => {
      if (file.name === 'b.heic') throw new Error('too large');
      return answer({});
    });
    const { container } = open('/photos');
    await screen.findByRole('region', { name: /May 2026/ });
    const files = ['a.jpg', 'b.heic', 'c.png', 'notes.txt'].map(
      (name) => new File(['x'], name, { type: { jpg: 'image/jpeg', png: 'image/png', txt: 'text/plain' }[name.split('.')[1]] ?? '' }),
    );
    fireEvent.change(container.querySelector('input[type=file]') as HTMLInputElement, { target: { files } });
    expect(await screen.findByText('2 photos added')).toBeInTheDocument();
    expect(screen.getByText('1 photo could not be added')).toBeInTheDocument();
    // A HEIC picture has no type in the browser; text is not a photo.
    expect(vi.mocked(documentService.upload).mock.calls.map(([file]) => file.name)).toEqual(['a.jpg', 'b.heic', 'c.png']);
  });

  it.each(['picked', 'dropped'])('names the videos and other files it skips when they are %s', async (how) => {
    vi.mocked(documentService.upload).mockResolvedValue(answer({}));
    const { container } = open('/photos');
    await screen.findByRole('region', { name: /May 2026/ });
    const files = [
      new File(['x'], 'a.jpg', { type: 'image/jpeg' }),
      new File(['x'], 'holiday.mov', { type: 'video/quicktime' }),
      ...Array.from({ length: 6 }, (_, i) => new File(['x'], `note-${i}.txt`, { type: 'text/plain' })),
    ];
    if (how === 'picked') fireEvent.change(container.querySelector('input[type=file]') as HTMLInputElement, { target: { files } });
    else fireEvent.drop(screen.getByRole('heading', { name: 'Photos' }), { dataTransfer: { files, types: ['Files'] } });
    const title = await screen.findByText('7 files were not added');
    const notice = title.closest('[role="status"]') as HTMLElement;
    expect(notice).toHaveTextContent('holiday.mov, note-0.txt');
    expect(notice).toHaveTextContent('and 2 more');
    expect(notice).toHaveTextContent('videos cannot be kept');
    await waitFor(() => expect(vi.mocked(documentService.upload).mock.calls.map(([file]) => file.name)).toEqual(['a.jpg']));
    await userEvent.click(within(notice).getByRole('button', { name: 'Close' }));
    expect(screen.queryByText('7 files were not added')).not.toBeInTheDocument();
  });

  it('asks before the page is left while photos are being added', async () => {
    let finish: (value: never) => void = () => undefined;
    vi.mocked(documentService.upload).mockImplementation(() => new Promise((done) => (finish = done)));
    const { container } = open('/photos');
    await screen.findByRole('region', { name: /May 2026/ });
    const asks = () => !window.dispatchEvent(new Event('beforeunload', { cancelable: true }));
    expect(asks()).toBe(false);
    const files = [new File(['x'], 'a.jpg', { type: 'image/jpeg' })];
    fireEvent.change(container.querySelector('input[type=file]') as HTMLInputElement, { target: { files } });
    expect(asks()).toBe(true);
    finish(answer({}));
    await waitFor(() => expect(asks()).toBe(false));
  });

  it('lets go of the words searched for when a person is picked', async () => {
    photos.get.mockResolvedValue(
      answer(detail(LAKE, { faces: [{ id: 'f-1', group_id: 'g-1', area: [0.1, 0.1, 0.2, 0.3], person: AN }] })),
    );
    open('/photos');
    const search = await screen.findByRole('searchbox', { name: 'Search photos' });
    await userEvent.type(search, 'lake');
    await waitFor(() => expect(where).toBe('/photos?q=lake'));
    // The old list is on screen until the new one is asked for.
    await waitFor(() => expect(photos.list).toHaveBeenCalledWith(expect.objectContaining({ query: 'lake' }), expect.anything()));
    await userEvent.click(await screen.findByRole('button', { name: /lake\.jpg/ }));
    const viewer = await screen.findByRole('dialog', { name: 'lake.jpg' });
    await userEvent.click(await within(viewer).findByRole('link', { name: 'Nguyễn Văn An' }));
    await waitFor(() => expect(where).toBe('/photos?person=p-1'));
    await waitFor(() => expect(screen.getByRole('searchbox', { name: 'Search photos' })).toHaveValue(''));
    // Longer than the pause after which typed words go to the address.
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(where).toBe('/photos?person=p-1');
  });
});

describe('people in photos', () => {
  it('names a person from the records', async () => {
    open('/photos?view=people');
    expect(await screen.findByRole('button', { name: /Nguyễn Văn An/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Add name' }));
    const dialog = await screen.findByRole('dialog', { name: 'Who is this?' });
    await userEvent.type(within(dialog).getByRole('searchbox'), 'an');
    await userEvent.click(await within(dialog).findByRole('button', { name: /Nguyễn Văn An/ }));
    await waitFor(() => expect(faces.change).toHaveBeenCalledWith('g-2', { party_id: 'p-1' }));
  });

  it('leaves passers-by out until asked', async () => {
    open('/photos?view=people');
    await screen.findByRole('button', { name: /Nguyễn Văn An/ });
    expect(screen.getAllByRole('button', { name: 'Add name' })).toHaveLength(1);
    await userEvent.click(screen.getByRole('button', { name: 'Show 1 person who is in one photo only' }));
    expect(screen.getAllByRole('button', { name: 'Add name' })).toHaveLength(2);
  });

  it('asks about two who look alike, and keeps the named one', async () => {
    faces.questions.mockResolvedValue(answer([{ first: group('g-2', 3), second: group('g-1', 5, AN) }]));
    open('/photos?view=people');
    const question = await screen.findByRole('region', { name: 'Is this the same person?' });
    await userEvent.click(within(question).getByRole('button', { name: 'Same person' }));
    await waitFor(() => expect(faces.merge).toHaveBeenCalledWith('g-1', 'g-2'));
  });

  it('can be turned off, on, and forgotten', async () => {
    open('/photos?view=people');
    await userEvent.click(await screen.findByRole('button', { name: 'Face recognition options' }));
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Delete all face data' }));
    const sure = await screen.findByRole('alertdialog');
    expect(faces.forgetAll).not.toHaveBeenCalled();
    photos.status.mockResolvedValue(answer({ ...STATUS, faces_enabled: false }));
    await userEvent.click(within(sure).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(faces.forgetAll).toHaveBeenCalled());
    await userEvent.click(await screen.findByRole('button', { name: 'Turn on' }));
    expect(faces.setEnabled).toHaveBeenCalledWith(true);
  });

  it('says when the server has no models', async () => {
    photos.status.mockResolvedValue(answer({ ...STATUS, faces_installed: false }));
    open('/photos?view=people');
    expect(await screen.findByText('Face recognition is not installed on this server')).toBeInTheDocument();
  });

  it('takes a wrong face out of a group', async () => {
    photos.get.mockResolvedValue(
      answer(detail(PARTY, { faces: [{ id: 'f-1', group_id: 'g-1', area: [0.1, 0.1, 0.2, 0.3], person: AN }] })),
    );
    open('/photos?photo=ph-2');
    const viewer = await screen.findByRole('dialog', { name: 'party.jpg' });
    expect(await within(viewer).findByRole('link', { name: 'Nguyễn Văn An' })).toHaveAttribute('href', '/photos?person=p-1');
    await userEvent.click(within(viewer).getByRole('button', { name: 'Options for Nguyễn Văn An' }));
    await userEvent.click(await screen.findByRole('menuitem', { name: 'This face is somebody else' }));
    await waitFor(() => expect(faces.move).toHaveBeenCalledWith({ face_ids: ['f-1'] }));
  });
});

describe('albums', () => {
  it('opens one as a filter', async () => {
    open('/photos?view=albums');
    await userEvent.click(await screen.findByRole('button', { name: /Tết 2026/ }));
    expect(where).toBe('/photos?album=al-1');
  });
});
