# Notes for AI coding agents

drum-midi-converter: converts drum MIDI files between the note maps of drum libraries (GetGood
Drums, Toontrack, RS Drums, General MIDI, custom maps). Rust core compiled to WASM, Svelte +
TypeScript UI in a Tauri 2 shell and as a static web build, plus a CLI. What it does is
specified in [SPEC.md](SPEC.md). Read [ADR.md](ADR.md) before changing direction;
[CONTRIBUTING.md](CONTRIBUTING.md) has the full developer guide.

Scope, order and status are in [docs/roadmap.md](docs/roadmap.md): one GitHub issue per item,
worked one issue per PR. Before picking or starting work, read its Status section and the
**Now** marker, and run `gh pr list` for what is already in review.

Issues are implemented by background workers, one per issue in its own worktree and PR, with
this session as coordinator that reviews every PR: use the `implement` skill. Its settings
(worker model, shared files, review checks) are in [.claude/workflow.yml](.claude/workflow.yml).

## Ground rules

- `crates/drum-map` holds all conversion logic: MIDI parse/write, map loading, tag matching,
  overrides, detection, the report. No UI and no filesystem access beyond file bytes (ADR-002).
- `crates/drum-map-wasm` and `crates/drum-map-cli` are thin layers over the core. No conversion
  logic in them.
- The frontend never converts, matches or maps notes. It calls the core through WASM.
- Tauri commands exist only for filesystem work: reading input, writing output, persisting user
  maps and settings (ADR-002). The web build does the same through browser file handling and
  localStorage.
- Drum maps are data: built-in maps are TOML in `data/maps/`, embedded at build time. Tags come
  from the vocabulary in [docs/tag-taxonomy.md](docs/tag-taxonomy.md); extend it, don't invent
  parallel names. Conversions come from tag matching, with per-pair overrides only where the
  generic rule is wrong (ADR-001). Substitutes for tags a target lacks are one shared table,
  `data/fallbacks.toml` (ADR-008).
- Never silently lose or guess: unmapped notes are kept (ADR-004), every fallback is reported
  as LOSSY (ADR-005), detection is only a hint (ADR-003).
- Non-drum data and file structure are preserved; only note events and their polyphonic
  aftertouch on converted drum tracks change (ADR-007, ADR-011).
- Library names are identifiers only: no vendor logos or branding assets.
- Significant design decisions get a new ADR in `ADR.md` (append; supersede, don't rewrite).

## Before you finish

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --dir app check      # svelte-check + tsc (builds the WASM package first)
pnpm --dir app lint
pnpm --dir app test       # vitest
pnpm --dir app build
```

New core behaviour needs tests that fail without the change; a new or changed map passes the
per-map tests. CLI changes update the golden files in `crates/drum-map-cli/tests/golden/`
deliberately. New WASM exports need a TS-side test that calls them. A PR that finishes a
roadmap item sets its Status row in `docs/roadmap.md` (rules in its Status section).

## Checking UI changes

- Browser: `pnpm --dir app dev`, open http://localhost:1420 (the web file handling, ADR-002).
- Real app window: `pnpm --dir app tauri dev`.
- CLI: `cargo run -p drum-map-cli -- in.mid --from <map> --to <map> -o out.mid --report`.
- On Windows, if linking fails with `LNK1104`, set `CARGO_TARGET_DIR` to a short path.
