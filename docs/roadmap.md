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
2. **M5**, v1.x features in priority order (M5.1 first). **Now**
3. **Stretch**, when M5 is done.
4. Next scope: not planned yet. New items get a row and an issue before work starts.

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

## Stretch

| Item | Issue | Depends on | Status |
|---|---|---|---|
| S.1 Full source-map auto-detection (Q1) | [#9][9] |  | Open |

[3]: https://github.com/sitzriese89/drum-midi-converter/issues/3
[4]: https://github.com/sitzriese89/drum-midi-converter/issues/4
[5]: https://github.com/sitzriese89/drum-midi-converter/issues/5
[6]: https://github.com/sitzriese89/drum-midi-converter/issues/6
[7]: https://github.com/sitzriese89/drum-midi-converter/issues/7
[8]: https://github.com/sitzriese89/drum-midi-converter/issues/8
[9]: https://github.com/sitzriese89/drum-midi-converter/issues/9
