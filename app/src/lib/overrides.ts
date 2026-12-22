// Per-note overrides for unmapped and lossy notes (ADR-004, SPEC §4.3), as the UI keeps them
// and as the WASM conversion call expects them.

/** One user decision that replaces what the conversion would do with a note. */
export type OverrideChoice =
  { kind: 'keep' } | { kind: 'drop' } | { kind: 'reassign'; note: number };

/** What the report's dropdown can pick. `default` is no override: the note follows the
 * mapping, or is kept when unmapped (ADR-004). An explicit `keep` also beats a mapping. */
export type Choice = OverrideChoice | { kind: 'default' };

/** Builds the `per_note` object for `convertMidi` from the override map. */
export function overridesPayload(
  overrides: Map<number, OverrideChoice>,
): Record<number, OverrideChoice> {
  return Object.fromEntries(overrides);
}
