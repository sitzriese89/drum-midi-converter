// A shown report and output always match the current picks (SPEC §4.2/§4.3, ADR-004).
// Runs against the real WASM core loaded in test-setup.ts.
import { beforeEach, describe, expect, it } from 'vitest';
import { Converter } from './converter.svelte';

/** Format-0 SMF: a GM kick (36) and second crash (57) on channel 10. */
const midi = new Uint8Array([
  0x4d, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xf4, 0x4d, 0x54, 0x72, 0x6b, 0, 0, 0, 20,
  0, 0x99, 36, 100, 0x60, 0x89, 36, 64, 0, 0x99, 57, 80, 0x60, 0x89, 57, 64, 0, 0xff, 0x2f, 0,
]);

/** A kit with one crash, so GM's second crash falls back to it (LOSSY). */
function kit(crashName = 'My Crash', crashNote = 5): string {
  return `id = "my-kit"\nname = "My Kit"\nvendor = "Me"\n
[notes.4]\nname = "My Kick"\ntag = "kick.1"\n
[notes.${crashNote}]\nname = "${crashName}"\ntag = "crash.1"\n`;
}

/** The note numbers of the note-on events in the converted file. */
function outputNotes(converter: Converter): number[] {
  const bytes = converter.converted!;
  return [...bytes].flatMap((byte, i) => (byte === 0x99 ? [bytes[i + 1]] : []));
}

let converter: Converter;

beforeEach(() => {
  converter = new Converter();
  converter.loadCatalog([kit()]);
  converter.setFromId('gm');
  converter.setToId('my-kit');
  converter.loadFile({ name: 'gm.mid', bytes: midi });
  converter.convert();
});

describe('a shown result matches the picks', () => {
  it('"keep as-is" on a LOSSY row leaves the note number unchanged', () => {
    expect(converter.report!.rows[1].lossy).toBe(true);
    expect(outputNotes(converter)).toEqual([4, 5]);

    converter.setOverride(57, { kind: 'keep' });
    expect(outputNotes(converter)).toEqual([4, 57]);
    expect(converter.defaultRows[1]).toMatchObject({ target_note: 5, target_name: 'My Crash' });

    converter.setOverride(57, { kind: 'default' });
    expect(outputNotes(converter)).toEqual([4, 5]);
  });

  it('converts again when the target changes', () => {
    converter.setToId('ggd-invasion');
    expect(converter.report!.rows[0].target_note).toBe(24);
    expect(outputNotes(converter)[0]).toBe(24);
    expect(converter.convertedTo).toBe(converter.maps.find((m) => m.id === 'ggd-invasion')!.name);
  });

  it('converts again when the source changes', () => {
    converter.setFromId('ggd-invasion');
    expect(converter.report!.rows[0].source_name).not.toBe('Bass Drum 1');
    const fresh = new Converter();
    fresh.loadCatalog([kit()]);
    fresh.setFromId('ggd-invasion');
    fresh.setToId('my-kit');
    fresh.loadFile({ name: 'gm.mid', bytes: midi });
    fresh.convert();
    expect(converter.report).toEqual(fresh.report);
    expect(converter.converted).toEqual(fresh.converted);
  });

  it('ends on the latest picks after quick changes', () => {
    converter.setToId('sd3');
    converter.setToId('ggd-invasion');
    converter.setToId('my-kit');
    expect(outputNotes(converter)).toEqual([4, 5]);
  });

  it('converts again when a user map in use is edited', () => {
    converter.loadCatalog([kit('Renamed', 7)]);
    expect(outputNotes(converter)).toEqual([4, 7]);
    expect(converter.report!.rows[1].target_name).toBe('Renamed');
  });

  it('clears the old result when the new conversion fails', () => {
    converter.setToId('no-such-map');
    expect(converter.report).toBeNull();
    expect(converter.converted).toBeNull();
    expect(converter.error).toMatch(/Conversion failed.*no-such-map/);
  });

  it('shows no result before Convert, whatever changes', () => {
    converter.loadFile({ name: 'again.mid', bytes: midi });
    converter.setToId('sd3');
    converter.setOverride(57, { kind: 'drop' });
    expect(converter.report).toBeNull();
    expect(converter.converted).toBeNull();
  });
});

describe('overrides on a map change', () => {
  beforeEach(() => {
    converter.setOverride(36, { kind: 'reassign', note: 5 });
    converter.setOverride(57, { kind: 'keep' });
  });

  it('a new target clears only the reassigns, and says so', () => {
    converter.setToId('sd3');
    expect([...converter.overrides]).toEqual([[57, { kind: 'keep' }]]);
    expect(converter.notice).toBe('The target map changed: cleared the override for note 36.');
    expect(outputNotes(converter)).toEqual([36, 57]);
    converter.setOverride(57, { kind: 'drop' });
    expect(converter.notice).toBeNull();
    converter.setToId('my-kit');
    expect(outputNotes(converter)).toEqual([4]);
    expect(converter.notice).toBeNull();
  });

  it('a new source clears all of them', () => {
    converter.setFromId('sd3');
    expect(converter.overrides.size).toBe(0);
    expect(converter.notice).toBe(
      'The source map changed: cleared the overrides for notes 36, 57.',
    );
  });

  it('picking the same map again clears nothing', () => {
    converter.setFromId('gm');
    converter.setToId('my-kit');
    expect(converter.overrides.size).toBe(2);
  });

  it('an edit that moves a reassigned note clears that reassign', () => {
    converter.loadCatalog([kit('My Crash', 7)]);
    expect([...converter.overrides.keys()]).toEqual([57]);
    expect(converter.notice).toMatch(/note 36/);
    expect(outputNotes(converter)).toEqual([4, 57]);
  });

  it('an edit that leaves the reassigned note alone keeps it', () => {
    converter.loadCatalog([kit()]);
    expect(converter.overrides.size).toBe(2);
    expect(converter.notice).toBeNull();
  });
});
