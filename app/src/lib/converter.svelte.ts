// Conversion flow state (SPEC §4.1–§4.3, ADR-003, ADR-004). Svelte 5 runes; the components
// hold the rendering, this holds the flow.

import { SvelteMap } from 'svelte/reactivity';

import {
  convertMidi,
  detectHints,
  listMaps,
  mapNotes,
  sourceCoverage,
  type Candidate,
  type MapInfo,
  type NoteName,
  type Report,
} from './drum-map';
import { DEFAULT_CHOICE, type OverrideChoice, overridesPayload } from './overrides';
import { type MidiFile, isTauri, pickMidiFile, saveMidiFile, writeTempFile } from './files';

/** Everything the conversion flow needs: file, picks, hint and the last conversion. */
export class Converter {
  /** The loaded input file, null until one is picked or dropped in. */
  file = $state<MidiFile | null>(null);
  /** All maps to pick from: the built-ins in catalog order, then the user maps. */
  maps = $state<MapInfo[]>([]);
  /** Chosen source and target map ids. */
  fromId = $state('');
  toId = $state('');
  /** Ranked detection candidates for the loaded file (ADR-003). */
  hints = $state<Candidate[]>([]);
  /** Fraction of the used notes the chosen source map covers. Null when unknown: before a
   * file is loaded, or when the file has no drum notes to check. */
  coverage = $state<number | null>(null);
  /** The target map's full note vocabulary, for reassign overrides (SPEC §4.2). */
  targetNotes = $state<NoteName[]>([]);
  /** Per-note overrides for unmapped and lossy notes, keyed by source note (ADR-004, §4.3). */
  overrides = $state<SvelteMap<number, OverrideChoice>>(new SvelteMap());
  /** The last conversion's report, null before the first conversion. */
  report = $state<Report | null>(null);
  /** The last conversion's output bytes, null before the first conversion. */
  converted = $state<Uint8Array | null>(null);
  /** Error message from a failed load or conversion. */
  error = $state<string | null>(null);

  /** The hint to display, if any: the best candidate with a confident-enough score. */
  hint = $derived.by(() => {
    const best = this.hints[0];
    return best && best.confidence >= 0.5 ? best : null;
  });

  /** True when the file's used notes don't all fit the chosen source map. */
  mismatch = $derived(this.coverage !== null && this.coverage < 1.0);

  /** True when a readable file is loaded but its coverage can't be told (never shown as 100%). */
  coverageUnknown = $derived(this.file !== null && this.coverage === null && this.error === null);

  /** The user's own maps as TOML texts, passed to the core with every call (ADR-009). */
  private userMaps: string[] = [];

  /**
   * Loads the catalog: the built-ins plus the user's own maps, given as TOML texts (SPEC §3.4).
   * Runs at startup and again whenever the user maps change, so an edited map takes effect in
   * the next conversion.
   */
  async loadCatalog(userMaps: string[] = []) {
    this.userMaps = userMaps;
    this.maps = await listMaps(userMaps);
    const known = (id: string) => this.maps.some((map) => map.id === id);
    if ((this.fromId && !known(this.fromId)) || (this.toId && !known(this.toId))) {
      // A picked map was deleted: the last result and its overrides belong to that map.
      this.report = null;
      this.converted = null;
      this.overrides = new SvelteMap();
    }
    // Startup, or a picked map was deleted: take the first map the other side doesn't use.
    if (!known(this.fromId)) {
      this.fromId = this.maps.find((map) => map.id !== this.toId)?.id ?? '';
    }
    if (!known(this.toId)) {
      this.toId = this.maps.find((map) => map.id !== this.fromId)?.id ?? '';
    }
    await this.loadTargetNotes();
    await this.checkSource();
  }

  /**
   * Loads a MIDI file and computes the detection hint (ADR-003: a hint,
   * never a decision — the source dropdown is not touched; the user picks,
   * optionally via the hint chip's Apply button).
   */
  async loadFile(file: MidiFile) {
    this.error = null;
    this.file = file;
    this.report = null;
    this.converted = null;
    this.overrides = new SvelteMap();
    await this.checkSource();
  }

  /** Computes the detection hints and the source map's coverage for the loaded file. */
  private async checkSource() {
    if (!this.file) return;
    const { name, bytes } = this.file;
    try {
      this.hints = await detectHints(bytes, this.userMaps);
      this.coverage = (await sourceCoverage(bytes, this.fromId, this.userMaps)) ?? null;
    } catch (e) {
      this.hints = [];
      this.coverage = null;
      this.error = `Could not read ${name}: ${message(e)}`;
    }
  }

  /** Opens the native open dialog (Tauri only; the web build picks through a file input). */
  async pickFile() {
    const picked = await pickMidiFile();
    if (picked) await this.loadFile(picked);
  }

  /** Re-checks the coverage after the user changes the source map. */
  async setFromId(id: string) {
    this.fromId = id;
    await this.checkSource();
  }

  /** Sets the target map and refreshes the full reassign vocabulary (SPEC §4.2). */
  async setToId(id: string) {
    this.toId = id;
    await this.loadTargetNotes();
  }

  /** Loads the full note vocabulary of the chosen target map. */
  async loadTargetNotes() {
    if (!this.toId) {
      this.targetNotes = [];
      return;
    }
    try {
      this.targetNotes = await mapNotes(this.toId, this.userMaps);
    } catch {
      this.targetNotes = [];
    }
  }

  /** Sets the override for one note (the report's dropdowns call this). */
  setOverride(note: number, choice: OverrideChoice) {
    if (choice.kind === DEFAULT_CHOICE.kind) {
      this.overrides.delete(note);
    } else {
      this.overrides.set(note, choice);
    }
  }

  /** Runs the conversion; re-running picks up the current overrides (ADR-004). */
  async convert() {
    if (!this.file || !this.fromId || !this.toId) return;
    this.error = null;
    try {
      const result = await convertMidi(
        this.file.bytes,
        this.fromId,
        this.toId,
        overridesPayload(this.overrides),
        this.userMaps,
      );
      this.report = result.report;
      this.converted = result.midi;
    } catch (e) {
      this.error = `Conversion failed: ${message(e)}`;
    }
  }

  /** Saves the converted file (native save dialog under Tauri, browser download on the web). */
  async save(name: string) {
    if (!this.converted) return null;
    return saveMidiFile(name, this.converted);
  }

  /** Writes the converted file to a temp path for drag-out (Q13). Tauri only. */
  async dragOut(name: string) {
    if (!this.converted || !isTauri()) return null;
    return writeTempFile(name, this.converted);
  }
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
