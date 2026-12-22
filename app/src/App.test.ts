// The web build's file handling (M4): no Tauri, so the picker button opens the browser file
// input, the converted file leaves as a download, and there is no drag-out link. Runs the
// whole App against the real WASM core (test-setup.ts) in jsdom, which has no Tauri globals.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from './App.svelte';
import { BROWSER_KEY_PREFIX } from './lib/user-maps.svelte';

/** Picks `bytes` in the browser file input and waits until the app shows it. */
async function pickFile(name: string, bytes: Uint8Array) {
  const input = screen.getByLabelText('Choose MIDI file') as HTMLInputElement;
  const file = new File([bytes as BlobPart], name, { type: 'audio/midi' });
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await fireEvent.change(input);
  await waitFor(() => expect(screen.getByText(name)).toBeInTheDocument());
}

/** Format-0 SMF: one kick hit (36) plus a cowbell (56) on channel 10. */
function drumMidi(): Uint8Array {
  return new Uint8Array([
    0x4d, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xf4, 0x4d, 0x54, 0x72, 0x6b, 0, 0, 0, 15,
    0, 0x99, 36, 100, 0x60, 0x89, 36, 64, 0, 0x99, 56, 80, 0x60, 0x89, 56, 64, 0x60, 0xff, 0x2f,
    0x00,
  ]);
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  localStorage.clear();
});

describe('App (web build)', () => {
  it('the picker button opens the browser file input', async () => {
    render(App);
    const input = screen.getByLabelText('Choose MIDI file') as HTMLInputElement;
    const click = vi.spyOn(input, 'click').mockImplementation(() => {});
    await fireEvent.click(screen.getByTestId('pick-file'));
    expect(click).toHaveBeenCalledOnce();
  });

  it('a picked file converts and downloads, with no drag-out link', async () => {
    const createObjectURL = vi.fn(() => 'blob:converted');
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() }));
    const anchorClick = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    render(App);
    // Wait for the catalog to fill the dropdowns.
    await waitFor(() =>
      expect(screen.getByLabelText('Source map').querySelectorAll('option').length).toBeGreaterThan(
        1,
      ),
    );

    await pickFile('groove.mid', drumMidi());

    await fireEvent.click(screen.getByRole('button', { name: 'Convert' }));
    const save = await screen.findByTestId('save');
    expect(save).toHaveTextContent('Download converted file');
    expect(screen.queryByTestId('drag-out')).toBeNull();

    await fireEvent.click(save);
    await waitFor(() => expect(anchorClick).toHaveBeenCalledOnce());
    const anchor = anchorClick.mock.contexts[0] as HTMLAnchorElement;
    expect(anchor.download).toMatch(/^groove \(.+\)\.mid$/);
    expect(anchor.href).toBe('blob:converted');
  });

  it('a stored user map converts, and an edit and a delete reach the converter', async () => {
    localStorage.setItem(
      BROWSER_KEY_PREFIX + 'my-kit',
      'id = "my-kit"\nname = "My Kit"\nvendor = "Me"\n\n[notes.36]\nname = "Boom"\ntag = "kick.1"\n',
    );
    render(App);
    const source = () => screen.getByLabelText('Source map') as HTMLSelectElement;
    await waitFor(() => expect(source()).toHaveTextContent('My Kit'));
    await pickFile('groove.mid', drumMidi());
    await fireEvent.change(source(), { target: { value: 'my-kit' } });
    // The map has 36 but not 56.
    await waitFor(() =>
      expect(screen.getByTestId('mismatch-warning')).toHaveTextContent('50% covered'),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Convert' }));
    expect(await screen.findByTestId('report-table')).toHaveTextContent('Boom');

    // Rename the note in the editor; the next conversion uses the saved edit.
    await fireEvent.click(screen.getByTestId('view-maps'));
    await fireEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    await fireEvent.input(await screen.findByDisplayValue('Boom'), { target: { value: 'Thud' } });
    await fireEvent.click(screen.getByTestId('save-map'));
    await waitFor(() => expect(screen.getByTestId('editor-status')).toHaveTextContent(/saved/));
    await fireEvent.click(screen.getByTestId('view-convert'));
    expect(source().value).toBe('my-kit');
    await fireEvent.click(screen.getByRole('button', { name: 'Convert' }));
    await waitFor(() => expect(screen.getByTestId('report-table')).toHaveTextContent('Thud'));

    // Delete the picked map: the pick moves to a map that exists, the old result is gone.
    await fireEvent.click(screen.getByTestId('view-maps'));
    await fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(screen.getByTestId('user-map-list')).toHaveTextContent('No user'));
    await fireEvent.click(screen.getByTestId('view-convert'));
    expect(source()).not.toHaveTextContent('My Kit');
    expect(source().value).toBe('gm');
    expect(screen.queryByTestId('report-table')).toBeNull();
  });

  it('says when the coverage of a file is unknown', async () => {
    render(App);
    const melody = drumMidi().map((b) => (b === 0x99 ? 0x90 : b === 0x89 ? 0x80 : b));
    await pickFile('melody.mid', melody);
    expect(await screen.findByTestId('coverage-unknown')).toHaveTextContent(/unknown/);
    expect(screen.queryByTestId('mismatch-warning')).toBeNull();
  });

  it('keeps the report, the dropdown and the file name in step with the picks', async () => {
    vi.stubGlobal(
      'URL',
      Object.assign(URL, { createObjectURL: () => 'blob:x', revokeObjectURL: vi.fn() }),
    );
    const anchorClick = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    render(App);
    const select = (label: string) => screen.getByLabelText(label) as HTMLSelectElement;
    await waitFor(() => expect(select('Target map').options.length).toBeGreaterThan(1));
    await pickFile('groove.mid', drumMidi());
    await fireEvent.click(screen.getByRole('button', { name: 'Convert' }));

    const cowbell = () => screen.getByRole('combobox', { name: 'Override for note 56' });
    await fireEvent.change(cowbell(), { target: { value: 'reassign:24' } });
    await fireEvent.change(select('Target map'), { target: { value: 'sd3' } });

    // No second click on Convert: the report is the new target's, the reassign is gone.
    expect(screen.getByTestId('overrides-notice')).toHaveTextContent('note 56');
    expect(screen.getByTestId('report-table')).not.toHaveTextContent('→ 24');
    await fireEvent.click(screen.getByTestId('save'));
    const anchor = anchorClick.mock.contexts[0] as HTMLAnchorElement;
    const target = select('Target map').selectedOptions[0].textContent!.trim();
    expect(anchor.download).toBe(`groove (${target}).mid`);
  });
});
