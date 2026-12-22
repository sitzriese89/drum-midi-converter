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
  type NoteRow,
  type Report,
} from './drum-map';
import { type Choice, type OverrideChoice, overridesPayload } from './overrides';
import { type MidiFile, isTauri, pickMidiFile, saveMidiFile, writeTempFile } from './files';

/**
 * Everything the conversion flow needs: file, picks, hint and the last conversion.
 *
 * A shown result always matches the current picks: whatever changes a map, a pick or an
 * override converts again at once. The core calls are synchronous and nothing here awaits
 * between changing a pick and converting, so quick changes can't finish out of order.
 */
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
  /** Per-note overrides for unmapped and lossy notes, keyed by source note (ADR-004, §4.3).
   * No entry means the default. */
  overrides = $state<SvelteMap<number, OverrideChoice>>(new SvelteMap());
  /** The last conversion's report, null before the first conversion. */
  report = $state<Report | null>(null);
  /** The last conversion's output bytes, null before the first conversion. */
  converted = $state<Uint8Array | null>(null);
  /** The rows of the same conversion without overrides: what each note does by default. */
  defaultRows = $state<NoteRow[]>([]);
  /** Name of the target map `converted` was made with. */
  convertedTo = $state('');
  /** Says which overrides the last map change cleared. */
  notice = $state<string | null>(null);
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
   * Runs at startup and again whenever the user maps change; a shown result is converted
   * again, so an edited map takes effect at once.
   */
  loadCatalog(userMaps: string[] = []) {
    this.userMaps = userMaps;
    this.maps = listMaps(userMaps);
    const known = (id: string) => this.maps.some((map) => map.id === id);
    const sourceGone = this.fromId !== '' && !known(this.fromId);
    const targetGone = this.toId !== '' && !known(this.toId);
    const oldTargetNotes = this.targetNotes;
    // Startup, or a picked map was deleted: take the first map the other side doesn't use.
    if (!known(this.fromId)) {
      this.fromId = this.maps.find((map) => map.id !== this.toId)?.id ?? '';
    }
    if (!known(this.toId)) {
      this.toId = this.maps.find((map) => map.id !== this.fromId)?.id ?? '';
    }
    this.loadTargetNotes();
    this.notice = null;
    // A deleted map takes its result with it: don't silently convert with another one.
    if (sourceGone || targetGone) this.clearResult();
    if (sourceGone) {
      this.clearOverrides('The source map was deleted', () => true);
    } else if (targetGone) {
      this.clearOverrides('The target map was deleted', isReassign);
    } else {
      // An edit of the target map can remove or rename the note a reassign points at.
      const name = (notes: NoteName[], note: number) => notes.find((n) => n.note === note)?.name;
      this.clearOverrides(
        'The target map changed',
        (choice) =>
          choice.kind === 'reassign' &&
          name(oldTargetNotes, choice.note) !== name(this.targetNotes, choice.note),
      );
    }
    this.checkSource();
    this.refresh();
  }

  /**
   * Loads a MIDI file and computes the detection hint (ADR-003: a hint,
   * never a decision — the source dropdown is not touched; the user picks,
   * optionally via the hint chip's Apply button).
   */
  loadFile(file: MidiFile) {
    this.error = null;
    this.notice = null;
    this.file = file;
    this.clearResult();
    this.overrides = new SvelteMap();
    this.checkSource();
  }

  /** Computes the detection hints and the source map's coverage for the loaded file. */
  private checkSource() {
    if (!this.file) return;
    const { name, bytes } = this.file;
    try {
      this.hints = detectHints(bytes, this.userMaps);
      this.coverage = sourceCoverage(bytes, this.fromId, this.userMaps) ?? null;
    } catch (e) {
      this.hints = [];
      this.coverage = null;
      this.error = `Could not read ${name}: ${message(e)}`;
    }
  }

  /** Opens the native open dialog (Tauri only; the web build picks through a file input). */
  async pickFile() {
    const picked = await pickMidiFile();
    if (picked) this.loadFile(picked);
  }

  /**
   * Changes the source map. Overrides belong to a source note, so all of them are cleared.
   */
  setFromId(id: string) {
    if (id === this.fromId) return;
    this.fromId = id;
    this.error = null;
    this.notice = null;
    this.clearOverrides('The source map changed', () => true);
    this.checkSource();
    this.refresh();
  }

  /**
   * Changes the target map and refreshes the reassign vocabulary (SPEC §4.2). A reassign
   * names a note of the old map and is cleared; keep and drop still mean the same.
   */
  setToId(id: string) {
    if (id === this.toId) return;
    this.toId = id;
    this.error = null;
    this.notice = null;
    this.loadTargetNotes();
    this.clearOverrides('The target map changed', isReassign);
    this.checkSource();
    this.refresh();
  }

  /** Loads the full note vocabulary of the chosen target map. */
  loadTargetNotes() {
    if (!this.toId) {
      this.targetNotes = [];
      return;
    }
    try {
      this.targetNotes = mapNotes(this.toId, this.userMaps);
    } catch {
      this.targetNotes = [];
    }
  }

  /** Sets the override for one note (the report's dropdowns call this). */
  setOverride(note: number, choice: Choice) {
    this.notice = null;
    if (choice.kind === 'default') {
      this.overrides.delete(note);
    } else {
      this.overrides.set(note, choice);
    }
    this.refresh();
  }

  /** Runs the conversion with the current picks and overrides (ADR-004). */
  convert() {
    if (!this.file || !this.fromId || !this.toId) return;
    const { bytes } = this.file;
    const run = (perNote: Record<number, OverrideChoice>) =>
      convertMidi(bytes, this.fromId, this.toId, perNote, this.userMaps);
    this.error = null;
    try {
      const result = run(overridesPayload(this.overrides));
      // With overrides, a row no longer says what the default is: ask the core.
      const defaults = this.overrides.size > 0 ? run({}) : result;
      this.report = result.report;
      this.defaultRows = defaults.report.rows;
      this.converted = result.midi;
      this.convertedTo = this.maps.find((map) => map.id === this.toId)?.name ?? this.toId;
    } catch (e) {
      this.clearResult();
      this.error = `Conversion failed: ${message(e)}`;
    }
  }

  /** Converts again if a result is shown. */
  private refresh() {
    if (this.report) this.convert();
  }

  private clearResult() {
    this.report = null;
    this.defaultRows = [];
    this.converted = null;
    this.convertedTo = '';
  }

  /** Clears the overrides that match and says so, giving `reason`. */
  private clearOverrides(reason: string, matches: (choice: OverrideChoice) => boolean) {
    const notes = [...this.overrides].filter(([, choice]) => matches(choice)).map(([note]) => note);
    if (notes.length === 0) return;
    for (const note of notes) this.overrides.delete(note);
    const what = notes.length === 1 ? 'override for note' : 'overrides for notes';
    this.notice = `${reason}: cleared the ${what} ${notes.sort((a, b) => a - b).join(', ')}.`;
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

const isReassign = (choice: OverrideChoice) => choice.kind === 'reassign';

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
