// Converting with the user's own maps (SPEC §3.4, Q6), from the editor's save to the converted
// file, the way App wires it: MapEditor -> UserMaps -> Converter.loadCatalog(userMaps.tomls).
// Runs against the real WASM core loaded in test-setup.ts.
import { beforeEach, describe, expect, it } from 'vitest';
import { Converter } from './converter.svelte';
import { MapEditor } from './map-editor.svelte';
import { browserMapStorage, UserMaps } from './user-maps.svelte';

/** Format-0 SMF: one hit on each of two notes on channel 10. */
function drumMidi(first: number, second: number): Uint8Array {
  return new Uint8Array([
    0x4d,
    0x54,
    0x68,
    0x64,
    0,
    0,
    0,
    6,
    0,
    0,
    0,
    1,
    0x01,
    0xf4,
    0x4d,
    0x54,
    0x72,
    0x6b,
    0,
    0,
    0,
    20,
    0,
    0x99,
    first,
    100,
    0x60,
    0x89,
    first,
    64,
    0,
    0x99,
    second,
    80,
    0x60,
    0x89,
    second,
    64,
    0,
    0xff,
    0x2f,
    0x00,
  ]);
}

let userMaps: UserMaps;
let editor: MapEditor;
let converter: Converter;

/** Saves the editor's draft and reloads the converter's catalog, like App's effect does. */
async function saveDraft() {
  expect(await editor.save()).toBe(true);
  await converter.loadCatalog(userMaps.tomls);
}

/** The report as `source note -> target note`. */
function mapping(): Record<number, number | null> {
  return Object.fromEntries(converter.report!.rows.map((r) => [r.source_note, r.target_note]));
}

beforeEach(async () => {
  localStorage.clear();
  userMaps = new UserMaps(browserMapStorage(localStorage));
  editor = new MapEditor(userMaps);
  converter = new Converter();
  await converter.loadCatalog(userMaps.tomls);
  // A kit with its kick on 4 and its cowbell on 5: notes no built-in map has.
  editor.newMap();
  editor.draft = {
    id: 'my-kit',
    name: 'My Kit',
    vendor: 'Me',
    description: null,
    notes: [
      { note: 4, name: 'My Kick', tag: 'kick.1' },
      { note: 5, name: 'My Cowbell', tag: 'percussion.cowbell' },
    ],
    fallback: null,
  };
  await saveDraft();
});

describe('converting with a saved user map', () => {
  it('is offered after the built-ins', () => {
    expect(converter.maps[0].id).toBe('gm');
    expect(converter.maps.at(-1)).toEqual({ id: 'my-kit', name: 'My Kit' });
  });

  it('works as the source, with real coverage and a detection hint', async () => {
    await converter.setFromId('my-kit');
    await converter.setToId('gm');
    await converter.loadFile({ name: 'mine.mid', bytes: drumMidi(4, 5) });
    expect(converter.coverage).toBe(1);
    expect(converter.hint).toMatchObject({ map_id: 'my-kit', confidence: 1 });
    await converter.convert();
    expect(converter.error).toBeNull();
    expect(mapping()).toEqual({ 4: 36, 5: 56 });
    expect(converter.report!.rows[0].source_name).toBe('My Kick');

    // A file it only half covers is a mismatch.
    await converter.loadFile({ name: 'other.mid', bytes: drumMidi(4, 40) });
    expect(converter.coverage).toBe(0.5);
    expect(converter.mismatch).toBe(true);
  });

  it('works as the target and offers its notes for reassigning', async () => {
    await converter.setFromId('gm');
    await converter.setToId('my-kit');
    expect(converter.targetNotes).toEqual([
      { note: 4, name: 'My Kick' },
      { note: 5, name: 'My Cowbell' },
    ]);
    // Kick and tambourine: the kit has no tambourine.
    await converter.loadFile({ name: 'gm.mid', bytes: drumMidi(36, 54) });
    await converter.convert();
    expect(mapping()).toEqual({ 36: 4, 54: null });
    converter.setOverride(54, { kind: 'reassign', note: 5 });
    await converter.convert();
    expect(mapping()).toEqual({ 36: 4, 54: 5 });
    expect(converter.report!.rows[1].target_name).toBe('My Cowbell');
  });

  it('uses a saved edit in the next conversion', async () => {
    await converter.setFromId('my-kit');
    await converter.setToId('gm');
    await converter.loadFile({ name: 'mine.mid', bytes: drumMidi(4, 0) });
    expect(converter.coverage).toBe(0.5);

    await editor.editStored('my-kit');
    editor.draft!.notes[1].note = 0;
    await saveDraft();
    // The pick stays, and the coverage of the loaded file follows the edit.
    expect(converter.fromId).toBe('my-kit');
    expect(converter.coverage).toBe(1);
    await converter.convert();
    expect(mapping()).toEqual({ 4: 36, 0: 56 });

    await converter.setToId('my-kit');
    expect(converter.targetNotes.map((n) => n.note)).toEqual([0, 4]);
  });

  it('deleting the picked map moves the pick to an existing map and drops its result', async () => {
    await converter.setFromId('gm');
    await converter.setToId('my-kit');
    await converter.loadFile({ name: 'gm.mid', bytes: drumMidi(36, 54) });
    converter.setOverride(54, { kind: 'reassign', note: 5 });
    await converter.convert();

    await editor.deleteMap('my-kit');
    await converter.loadCatalog(userMaps.tomls);
    expect(converter.maps.map((m) => m.id)).not.toContain('my-kit');
    expect(converter.fromId).toBe('gm');
    expect(converter.toId).toBe('ggd-invasion');
    expect(converter.targetNotes.length).toBeGreaterThan(10);
    expect(converter.hints.map((h) => h.map_id)).not.toContain('my-kit');
    expect(converter.report).toBeNull();
    expect(converter.converted).toBeNull();
    expect(converter.overrides.size).toBe(0);
    await converter.convert();
    expect(converter.error).toBeNull();
    expect(converter.report).not.toBeNull();
  });

  it('deleting another map keeps the picks and the result', async () => {
    await converter.setFromId('gm');
    await converter.setToId('sd3');
    await converter.loadFile({ name: 'gm.mid', bytes: drumMidi(36, 38) });
    await converter.convert();
    await editor.deleteMap('my-kit');
    await converter.loadCatalog(userMaps.tomls);
    expect(converter.fromId).toBe('gm');
    expect(converter.toId).toBe('sd3');
    expect(converter.report).not.toBeNull();
  });
});
