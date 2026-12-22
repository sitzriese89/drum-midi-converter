# Roadmap

Where drum-midi-converter is going, in order. Each item is a GitHub issue; milestones group
them. What the tool does is in [SPEC.md](../SPEC.md); design decisions are in
[ADR.md](../ADR.md).

## Status

The **Status** column of every table below says what is on `main`: **Done (#PR)**, **Partly
done (#PR: what)** or **Open**. Work in review isn't listed here: `gh pr list` shows it, and
each PR names its issue with `Fixes #n`.

- The PR that finishes an item sets its row to Done in the same PR, so the status is right the
  moment it merges. A PR that finishes part of an item says which part.
- A PR opened without that update: set the row when merging it.
- **Now** in "Order of work" marks the current step; move it when a step is complete.
- New scope gets a row (and an issue) before work starts.

M0–M4 were built before this format, without issues; they are listed as done for the record.

## Order of work

1. **M0–M4**: skeleton, core, CLI, frontend + Tauri, web build (done).
2. **M6**, v1 gaps: bugs and missing v1 promises. **Now**
3. **M7**, all GetGood Drums kits. Needs M6.1 and M6.7.
4. **M5**, v1.x features in priority order (M5.1 first).
5. **Stretch**, when M5 is done.

M6 and M7 were planned after M5 but come first: M6 fixes wrong conversions, and M7 builds on
it. M6.1 and M6.6 change the conversion pipeline, like M5.1 and M5.3, so they go in different
waves; so do M6.2–M6.5, where they share the converter state and `App.svelte`.

Items whose dependencies are done can run in parallel. The coordinator groups them into waves
of issues that don't touch the same files (`implement` skill).

## M0–M4 · v1 (done)

| Item | Status |
|---|---|
| M0 Repository skeleton: SPEC, ADRs, roadmap, licenses, workspace | Done |
| M1 Core crate: TOML map schema, built-in catalog v1 (Q8, data unofficial, see `data/research/`), MIDI I/O preserving non-drum data (ADR-007), tag matching + overrides + LOSSY report, unmapped passthrough (Q3), detection hint (Q1), per-map and round-trip property tests | Done |
| M2 CLI: convert, `--report`, `--list-maps`, `--unmapped keep\|drop\|reassign=N`, golden-file tests | Done |
| M3 Frontend + Tauri: WASM bindings, map dropdowns with detection hint, table-first report with overrides (Q10), save dialog + drag-out (Q13), filesystem-only Tauri shell (ADR-002), custom map editor + import/export (Q6) | Done |
| M4 Web build: static build deployed to GitHub Pages on `v*` tags; browser file handling, user maps in localStorage | Done (#1) |

## M5 · v1.x features

In priority order. M5.1 and M5.3 both change the conversion pipeline (`midi.rs`, `convert.rs`,
`report.rs`), so they go in different waves; the rest can run in parallel.

| Item | Issue | Depends on | Status |
|---|---|---|---|
| M5.1 Velocity curves per pair (Q11, high priority) | [#3][3] |  | Open |
| M5.2 In-app audition: WebAudio A/B, source vs converted (Q13) | [#4][4] |  | Open |
| M5.3 Round-robin alternates for missing articulations (Q13) | [#5][5] |  | Open |
| M5.4 Batch conversion (Q5) | [#6][6] |  | Open |
| M5.5 SVG kit-diagram preview (Q10) | [#7][7] |  | Open |
| M5.6 Multitrack file support (Q4) | [#8][8] |  | Open |

## M6 · v1 gaps

Found in the review of 2026-12-22. M6.1 to M6.6 and M6.8 are bugs. M6.7 and M6.9 were promised for v1
and are missing.

| Item | Issue | Depends on | Status |
|---|---|---|---|
| M6.1 Fallbacks: no kit piece unmapped or on the wrong cymbal between built-in maps | [#11][11] |  | Done (#30) |
| M6.2 User maps usable in conversion, detection and the CLI (Q6) | [#12][12] |  | Done (#29) |
| M6.3 Report and output always match the current picks (Q3, Q10) | [#13][13] |  | Done (#31) |
| M6.4 Detection hint that doesn't favour the biggest map (Q1) | [#14][14] |  | Open |
| M6.5 Say when a file has no drum track to convert (Q4) | [#15][15] |  | Open |
| M6.6 Cymbal chokes follow their note | [#16][16] |  | Done (#32) |
| M6.7 Strict checks for built-in maps, property tests (SPEC §2.5) | [#17][17] |  | Done (#33) |
| M6.8 Drag-out into a DAW checked and fixed (Q13) | [#18][18] |  | Open |
| M6.9 Desktop release builds on tags (SPEC §2.4) | [#19][19] |  | Partly done (#27: workflow; no build started by hand yet) |

## M7 · All GetGood Drums kits

Every drum library in GGD's shop. Included so far: Invasion, Modern & Massive ('GGD' preset)
and One Kit Wonder: Modern Fusion. Not drum kits, so not planned: Slammers: Power Vault
(one-shot samples), Smash and Grab (compressor), the Nolly bass library, Studio Cabs.

| Item | Issue | Depends on | Status |
|---|---|---|---|
| M7.1 Map catalogue for many kits and mapping presets, grouped pickers | [#20][20] | M6.1, M6.7 | Open |
| M7.2 One Kit Wonder: the eight missing kits | [#21][21] | M7.1 | Open |
| M7.3 Matt Halpern, P IV, P V, Benny Greb, Modern & Massive 1 (default) and 2, MIDI pack format | [#22][22] | M7.1 | Open |
| M7.4 Mapping presets 'GGD', 'GM' and 'Halpern' | [#23][23] | M7.1, M7.2, M7.3 | Open |
| M7.5 Invasion 2, Matt Garstka, The Downbeat (no published note table) | [#24][24] | M7.1, data from an owner | Open |

## Stretch

| Item | Issue | Depends on | Status |
|---|---|---|---|
| S.1 Full source-map auto-detection (Q1) | [#9][9] |  | Open |
| S.2 Hi-hat openness from the pedal controller (CC 4) | [#25][25] | M6.1 | Open |

[3]: https://github.com/sitzriese89/drum-midi-converter/issues/3
[4]: https://github.com/sitzriese89/drum-midi-converter/issues/4
[5]: https://github.com/sitzriese89/drum-midi-converter/issues/5
[6]: https://github.com/sitzriese89/drum-midi-converter/issues/6
[7]: https://github.com/sitzriese89/drum-midi-converter/issues/7
[8]: https://github.com/sitzriese89/drum-midi-converter/issues/8
[9]: https://github.com/sitzriese89/drum-midi-converter/issues/9
[11]: https://github.com/sitzriese89/drum-midi-converter/issues/11
[12]: https://github.com/sitzriese89/drum-midi-converter/issues/12
[13]: https://github.com/sitzriese89/drum-midi-converter/issues/13
[14]: https://github.com/sitzriese89/drum-midi-converter/issues/14
[15]: https://github.com/sitzriese89/drum-midi-converter/issues/15
[16]: https://github.com/sitzriese89/drum-midi-converter/issues/16
[17]: https://github.com/sitzriese89/drum-midi-converter/issues/17
[18]: https://github.com/sitzriese89/drum-midi-converter/issues/18
[19]: https://github.com/sitzriese89/drum-midi-converter/issues/19
[20]: https://github.com/sitzriese89/drum-midi-converter/issues/20
[21]: https://github.com/sitzriese89/drum-midi-converter/issues/21
[22]: https://github.com/sitzriese89/drum-midi-converter/issues/22
[23]: https://github.com/sitzriese89/drum-midi-converter/issues/23
[24]: https://github.com/sitzriese89/drum-midi-converter/issues/24
[25]: https://github.com/sitzriese89/drum-midi-converter/issues/25
