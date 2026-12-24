import { useState } from 'react';
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../../services/api', async () => (await import('./intakeMocks')).apiModule);

import { UploadSection } from '../upload/UploadSection';
import { READABLE_EXTENSIONS } from '../../../lib/readableTypes';
import { isLit } from '../../board/litStore';
import { api, apiError, documentService, labelService, ok, serveDefaults } from './intakeMocks';
import { renderIntake, resetIntakeState, settle } from './intakeTestUtils';

const pdf = (name = 'invoice.pdf', size = 2048) => {
  const file = new File(['x'], name, { type: 'application/pdf' });
  Object.defineProperty(file, 'size', { value: size });
  return file;
};

const fileInput = () => screen.getByLabelText('Choose files', { selector: 'input' });

async function addFiles(user: ReturnType<typeof userEvent.setup>, files: File[]) {
  await user.upload(fileInput(), files);
  return screen.findByRole('grid', { name: 'Files to upload' });
}

beforeEach(() => {
  resetIntakeState();
  serveDefaults();
});

describe('Add documents: drop area (ported from UploadZone)', () => {
  it('renders the drop area with its title', async () => {
    renderIntake(<UploadSection />);
    await settle();
    expect(screen.getByRole('group', { name: 'Drop files to add' })).toBeInTheDocument();
    expect(screen.getByText('Drop files to add')).toBeInTheDocument();
  });

  it('lists the file types and the size the server takes', async () => {
    renderIntake(<UploadSection />);
    await settle();
    // Whole families by their name, the rest one by one.
    expect(screen.getByText('PDF, PNG, JPG, HEIC, DOCX, MD, max 200 MB per file')).toBeInTheDocument();
  });

  it('takes everything the server reads while it has not said', async () => {
    documentService.uploadOptions.mockImplementation(() => Promise.reject(apiError(404)));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    expect(
      screen.getByText('PDF, Word, Excel, PowerPoint, OpenDocument, pictures, text, web pages and data, max 50 MB per file'),
    ).toBeInTheDocument();
    // Browsers know no type for many of these, so none is given.
    const files = READABLE_EXTENSIONS.map((ext) => new File(['x'], `file.${ext.toUpperCase()}`));
    await addFiles(user, files);
    expect(screen.getByRole('button', { name: `Upload all (${files.length})` })).toBeEnabled();
    for (const ext of ['heic', 'webp', 'xlsx', 'odt', 'md', 'csv']) expect(READABLE_EXTENSIONS).toContain(ext);
  });

  it('shows the Choose files button', async () => {
    renderIntake(<UploadSection />);
    await settle();
    expect(screen.getByRole('button', { name: 'Choose files' })).toBeInTheDocument();
  });

  it('hides the dropzone file input from assistive tech', async () => {
    renderIntake(<UploadSection />);
    await settle();
    // react-dropzone >= 16 leaves the input in the accessibility tree, where browsers
    // announce a file input as a second "Choose files" button (jsdom gives it no role).
    expect(fileInput()).toHaveAttribute('aria-hidden', 'true');
  });

  it('keeps Choose files enabled and pressable', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const button = screen.getByRole('button', { name: 'Choose files' });
    await user.click(button);
    expect(button).toBeEnabled();
  });

  it('has a labelled file input for choosing files', async () => {
    renderIntake(<UploadSection />);
    await settle();
    expect(fileInput()).toHaveAttribute('type', 'file');
    expect(fileInput()).toHaveAttribute('multiple');
  });
});

describe('Add documents: upload board', () => {
  it('lists chosen files as pending with name, size, progress and status', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf'), pdf('b.pdf', 1024 * 1024)]);
    const heads = within(grid)
      .getAllByRole('columnheader')
      .map((h) => h.textContent);
    expect(heads.slice(0, 4)).toEqual(['Name', 'Size', 'Progress', 'Status']);
    const row = within(grid).getByRole('row', { name: /b\.pdf/ });
    expect(row).toHaveTextContent('1 MB');
    expect(row).toHaveTextContent(/pending/i);
    expect(
      within(row).getByRole('progressbar', { name: 'Upload progress for b.pdf' }),
    ).toHaveAttribute('aria-valuenow', '0');
    expect(screen.getByRole('button', { name: 'Upload all (2)' })).toBeEnabled();
  });

  it('shows only the drop area until a file is chosen', async () => {
    renderIntake(<UploadSection />);
    await settle();
    expect(screen.queryByRole('grid')).toBeNull();
    expect(screen.queryByRole('heading', { name: 'Apply to these uploads' })).toBeNull();
    expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Choose files']);
  });

  it('names the files it does not take, with the reason', async () => {
    const user = userEvent.setup({ applyAccept: false });
    renderIntake(<UploadSection />);
    await settle();
    const film = new File(['x'], 'holiday.mov', { type: 'video/quicktime' });
    await user.upload(fileInput(), [pdf('huge.pdf', 200 * 1024 * 1024 + 1), film, pdf('ok.pdf', 60 * 1024 * 1024)]);
    const notice = await screen.findByRole('alert');
    expect(notice).toHaveTextContent('huge.pdf: Larger than 200 MB.');
    expect(notice).toHaveTextContent('holiday.mov: This file type is not supported.');
    expect(screen.queryByRole('row', { name: /huge\.pdf|holiday\.mov/ })).not.toBeInTheDocument();
    expect(screen.getByRole('row', { name: /ok\.pdf/ })).toBeInTheDocument();
  });

  it('counts the rejected files beyond the first few', async () => {
    const user = userEvent.setup({ applyAccept: false });
    renderIntake(<UploadSection />);
    await settle();
    await user.upload(fileInput(), Array.from({ length: 8 }, (_, i) => new File(['x'], `film-${i}.mov`)));
    const notice = await screen.findByRole('alert');
    expect(within(notice).getAllByRole('listitem')).toHaveLength(6);
    expect(notice).toHaveTextContent('and 3 more');
  });

  it('uploads with progress, then marks the new document', async () => {
    api.post.mockImplementation(
      (
        _url: string,
        _form: FormData,
        config: { onUploadProgress?: (e: { loaded: number; total: number }) => void },
      ) => {
        config.onUploadProgress?.({ loaded: 50, total: 100 });
        return ok({ id: 'doc-42' });
      },
    );
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    const row = within(grid).getByRole('row', { name: /a\.pdf/ });
    await waitFor(() => expect(row).toHaveAttribute('data-changed', 'true'));
    expect(within(row).getByText('New')).toBeInTheDocument();
    expect(within(row).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
    expect(isLit('document', 'doc-42')).toBe(true);
    const [url, form] = api.post.mock.calls[0];
    expect(url).toBe('/documents');
    expect((form as FormData).get('file')).toBeInstanceOf(File);
  });

  it('starts from the saved languages, and leaves them to the server when they are not changed', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    await addFiles(user, [pdf('a.pdf')]);
    const chosen = await screen.findByRole('list', { name: 'Selected languages' });
    expect(within(chosen).getAllByRole('listitem').map((li) => li.textContent)).toEqual([
      'English',
      'German(Primary)',
    ]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() => expect(api.post).toHaveBeenCalled());
    const form = api.post.mock.calls[0][1] as FormData;
    expect([...form.keys()].filter((key) => key.startsWith('ocr_language'))).toEqual([]);
  });

  it('sends the languages picked for these uploads, the primary one first', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    await addFiles(user, [pdf('a.pdf')]);
    await user.click(await screen.findByRole('button', { name: 'Remove English' }));
    await user.click(screen.getByRole('button', { name: /Add more languages/ }));
    await user.click(screen.getByRole('checkbox', { name: 'English' }));
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() => expect(api.post).toHaveBeenCalled());
    const form = api.post.mock.calls[0][1] as FormData;
    expect([form.get('ocr_languages[0]'), form.get('ocr_languages[1]')]).toEqual(['deu', 'eng']);
  });

  it("sends the file's own date ahead of the file", async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const lastModified = Date.UTC(2019, 4, 1, 8, 30);
    await addFiles(user, [new File(['x'], 'old.pdf', { type: 'application/pdf', lastModified })]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() => expect(api.post).toHaveBeenCalled());
    const form = api.post.mock.calls[0][1] as FormData;
    expect(form.get('original_modified_at')).toBe('2019-05-01T08:30:00.000Z');
    expect([...form.keys()]).toEqual(['original_modified_at', 'file']);
  });

  it('adds the chosen labels to each uploaded document', async () => {
    const finance = {
      id: 'lbl-1',
      name: 'Finance',
      color: '#0969da',
      created_at: '',
      updated_at: '',
      document_count: 0,
      source_count: 0,
    };
    api.get.mockImplementation((url: string) =>
      url.startsWith('/labels') ? ok([finance]) : ok({}),
    );
    api.post.mockImplementation(() => ok({ id: 'doc-l' }));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf')]);
    await user.click(await screen.findByRole('combobox', { name: 'Labels' }));
    await user.click(await screen.findByRole('option', { name: /Finance/ }));
    await user.keyboard('{Escape}');
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() =>
      expect(labelService.bulkAssign).toHaveBeenCalledWith(['doc-l'], ['lbl-1'], 'add'),
    );
    expect(within(grid).getByRole('row', { name: /a\.pdf/ })).not.toHaveTextContent(
      'labels could not be added',
    );
  });

  it('says so when the upload worked but its labels could not be added', async () => {
    const finance = {
      id: 'lbl-1',
      name: 'Finance',
      color: '#0969da',
      created_at: '',
      updated_at: '',
      document_count: 0,
      source_count: 0,
    };
    api.get.mockImplementation((url: string) =>
      url.startsWith('/labels') ? ok([finance]) : ok({}),
    );
    api.post.mockImplementation(() => ok({ id: 'doc-l' }));
    labelService.bulkAssign.mockImplementation(() => Promise.reject(apiError(500)));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf')]);
    await user.click(await screen.findByRole('combobox', { name: 'Labels' }));
    await user.click(await screen.findByRole('option', { name: /Finance/ }));
    await user.keyboard('{Escape}');
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    const row = within(grid).getByRole('row', { name: /a\.pdf/ });
    await waitFor(() =>
      expect(row).toHaveTextContent('Uploaded, but the labels could not be added.'),
    );
    expect(isLit('document', 'doc-l')).toBe(true);
  });

  it('does not touch labels when none are chosen', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    await addFiles(user, [pdf('a.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() => expect(isLit('document', 'doc-new')).toBe(true));
    expect(labelService.bulkAssign).not.toHaveBeenCalled();
  });

  it.each([
    ['the server', apiError(413, 'UPLOAD_TOO_LARGE', 'too big')],
    ['a proxy', { response: { status: 413, data: '<html>413 Request Entity Too Large</html>' } }],
  ])('shows a file %s finds too large with Retry, and retrying succeeds', async (_who, error) => {
    api.post.mockImplementationOnce(() => Promise.reject(error));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    const row = within(grid).getByRole('row', { name: /a\.pdf/ });
    await waitFor(() => expect(row).toHaveTextContent('The file is too large.'));
    expect(row).toHaveTextContent(/failed/i);
    api.post.mockImplementation(() => ok({ id: 'doc-7' }));
    await user.click(within(row).getByRole('button', { name: 'Retry a.pdf' }));
    await waitFor(() => expect(isLit('document', 'doc-7')).toBe(true));
  });

  it('falls back to the server message for errors without a known code', async () => {
    api.post.mockImplementationOnce(() =>
      Promise.reject(apiError(400, undefined, 'Filename contains invalid characters')),
    );
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() =>
      expect(within(grid).getByRole('row', { name: /a\.pdf/ })).toHaveTextContent(
        'Filename contains invalid characters',
      ),
    );
  });

  it('says why labels are missing when they cannot be loaded', async () => {
    api.get.mockImplementation(() => Promise.reject(apiError(500)));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await addFiles(user, [pdf('a.pdf')]);
    expect(
      await screen.findByText('Labels could not be loaded. You can still upload without them.'),
    ).toBeInTheDocument();
  });

  it('does not upload twice or count a failure when a row is retried during "Upload all"', async () => {
    const releases: Array<() => void> = [];
    api.post.mockImplementation(() => Promise.reject(apiError(400, undefined, 'boom')));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf'), pdf('b.pdf'), pdf('c.pdf'), pdf('d.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Upload all (4)' }));
    const rowD = within(grid).getByRole('row', { name: /d\.pdf/ });
    await waitFor(() => expect(rowD).toHaveTextContent('boom'));
    expect(api.post).toHaveBeenCalledTimes(4);

    // Second batch: the first three hang, so d.pdf waits in the queue.
    api.post.mockImplementation(
      () =>
        new Promise((resolve) =>
          releases.push(() => resolve({ data: { id: `doc-${releases.length}` } })),
        ),
    );
    await user.click(screen.getByRole('button', { name: 'Upload all (4)' }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(7));
    // Retry d.pdf from its row while the batch is still busy; it succeeds.
    api.post.mockImplementationOnce(() => ok({ id: 'doc-d' }));
    await user.click(within(rowD).getByRole('button', { name: 'Retry d.pdf' }));
    await waitFor(() => expect(isLit('document', 'doc-d')).toBe(true));
    releases.forEach((r) => r());
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Upload all (0)' })).toBeDisabled(),
    );
    await settle();
    expect(api.post).toHaveBeenCalledTimes(8);
    expect(rowD).not.toHaveTextContent(/failed/i);
  });

  it('removes a pending file and clears finished ones', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf'), pdf('b.pdf')]);
    await user.click(within(grid).getByRole('button', { name: 'Remove a.pdf' }));
    expect(within(grid).queryByRole('row', { name: /a\.pdf/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Clear finished' })).toBeEnabled(),
    );
    await user.click(screen.getByRole('button', { name: 'Clear finished' }));
    expect(screen.queryByRole('grid')).toBeNull();
  });

  it('opens a finished document from its row', async () => {
    api.post.mockImplementation(() => ok({ id: 'doc-9' }));
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    const grid = await addFiles(user, [pdf('a.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() =>
      expect(within(grid).getByRole('row', { name: /a\.pdf/ })).toHaveAttribute(
        'data-changed',
        'true',
      ),
    );
    await user.click(within(grid).getByRole('rowheader', { name: /a\.pdf/ }));
    expect(screen.getByRole('status', { name: 'location', hidden: true })).toHaveTextContent(
      '/intake?document=doc-9',
    );
  });

  it('offers the OCR language and label pickers', async () => {
    const user = userEvent.setup();
    renderIntake(<UploadSection />);
    await settle();
    await addFiles(user, [pdf('a.pdf')]);
    expect(await screen.findByRole('heading', { name: 'Apply to these uploads' })).toBeInTheDocument();
    expect(screen.getAllByText(/^OCR languages/i)).toHaveLength(1);
    expect(screen.getByText('Labels')).toBeInTheDocument();
  });
});

describe('Add documents: files outlive the page', () => {
  function Tabs() {
    const [shown, setShown] = useState(true);
    return (
      <>
        <button onClick={() => setShown((s) => !s)}>Switch</button>
        {shown ? <UploadSection /> : <p>Another tab</p>}
      </>
    );
  }
  const asksBeforeLeaving = () => {
    const event = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(event);
    return event.defaultPrevented;
  };

  it('keeps the files that wait while another tab is shown', async () => {
    const user = userEvent.setup();
    renderIntake(<Tabs />);
    await settle();
    await addFiles(user, [pdf('a.pdf')]);
    await user.click(screen.getByRole('button', { name: 'Switch' }));
    expect(screen.getByText('Another tab')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Switch' }));
    expect(await screen.findByRole('row', { name: /a\.pdf/ })).toBeInTheDocument();
  });

  it('asks before the page is left while files wait, until they are uploaded', async () => {
    const user = userEvent.setup();
    renderIntake(<Tabs />);
    await settle();
    expect(asksBeforeLeaving()).toBe(false);
    await addFiles(user, [pdf('a.pdf')]);
    expect(asksBeforeLeaving()).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Switch' }));
    expect(asksBeforeLeaving()).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Switch' }));
    await user.click(await screen.findByRole('button', { name: 'Upload all (1)' }));
    await waitFor(() => expect(isLit('document', 'doc-new')).toBe(true));
    await waitFor(() => expect(asksBeforeLeaving()).toBe(false));
  });
});
