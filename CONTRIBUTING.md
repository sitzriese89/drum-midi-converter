# Contributing

Bug reports, map corrections and code are welcome. Before larger changes, read
[SPEC.md](SPEC.md) (what the tool does) and [ADR.md](ADR.md) (why things are the way they are).
Opening an issue to discuss is a good first step.

## Development setup

Prerequisites (all platforms):

1. [Rust](https://rustup.rs) stable, with the `wasm32-unknown-unknown` target:
   `rustup target add wasm32-unknown-unknown`.
2. [Node.js](https://nodejs.org) LTS (24) and [pnpm](https://pnpm.io) (the version is pinned in
   `app/package.json`).
3. Tauri 2 system dependencies ([Tauri prerequisites](https://tauri.app/start/prerequisites/)),
   only needed for the desktop app.

Then, from the repository root:

```bash
pnpm --dir app install   # frontend tooling, including wasm-pack
pnpm --dir app dev       # builds the WASM package, serves the UI on http://localhost:1420
```

How the pieces fit:

- The Cargo workspace (root `Cargo.toml`) holds `crates/drum-map` (the core),
  `crates/drum-map-wasm` (bindings), `crates/drum-map-cli` and the Tauri shell `app/src-tauri`.
- `pnpm --dir app wasm` runs `wasm-pack` on `crates/drum-map-wasm` and writes the package to
  `app/src/lib/wasm/` (generated, git-ignored). `dev`, `build`, `check` and `test` run it first.
- The same frontend runs in Tauri and as a static web build; only file handling and storage of
  user maps differ (ADR-002).
- CI (`.github/workflows/ci.yml`) runs the checks from [AGENTS.md](AGENTS.md) on Linux and
  clippy plus tests for the whole workspace, Tauri included, on Windows. `web.yml` deploys the
  web build to GitHub Pages on `v*` tags.

> **`LNK1104: cannot open file ...` while linking on Windows?** The build path is too long for
> the linker. Clone to a short path or set `CARGO_TARGET_DIR` to a short folder.

## Everyday commands

| What | Command |
|---|---|
| UI in a browser | `pnpm --dir app dev` → http://localhost:1420 |
| Desktop app | `pnpm --dir app tauri dev` |
| CLI | `cargo run -p drum-map-cli -- in.mid --from <map> --to <map> -o out.mid --report` |
| End-to-end core check | `cargo run -p drum-map --example smoke` |
| Rust tests | `cargo test --workspace` |
| Rust format / lint (CI fails on warnings) | `cargo fmt --all` / `cargo clippy --workspace --all-targets -- -D warnings` |
| Frontend type check / lint / tests | `pnpm --dir app check` / `pnpm --dir app lint` / `pnpm --dir app test` |
| Production build (incl. WASM) | `pnpm --dir app build` |
| Format the frontend | `pnpm --dir app format` |

## Project layout

```
crates/drum-map/        conversion core: MIDI I/O, maps, tag matching, report
crates/drum-map-wasm/   wasm-bindgen bindings
crates/drum-map-cli/    the drum-midi-converter CLI (golden-file tests in tests/)
app/                    Svelte + TypeScript frontend (Vite)
  src-tauri/            Tauri 2 shell: filesystem commands only
data/maps/              built-in drum maps (TOML, embedded)
data/fallbacks.toml     substitutes for articulations a target map lacks
data/overrides/         per-pair override tables
data/research/          where the map data comes from
docs/                   roadmap, tag taxonomy
```

## Common contributions

### Fix or add a drum map

Edit or add a TOML file in `data/maps/`, using tags from
[docs/tag-taxonomy.md](docs/tag-taxonomy.md). Note where the data comes from in
`data/research/`. Run `cargo test -p drum-map`. It rejects a built-in map with a misspelled
field, a note or tag listed twice, an empty name, a tag that isn't in the taxonomy's tag list,
or a fallback rule that doesn't start from a tag of that map.

### Fix a wrong conversion between two maps

Prefer fixing the tags. When a substitute for a missing articulation is a poor choice in
general, change the shared table `data/fallbacks.toml` (it affects every pair, so check the
others). Only when the generic tag matching is wrong for one pair, add a rule in
`data/overrides/<from>-to-<to>.toml` (format in its README).

## Pull requests

One issue per PR, with `Fixes #n` in the body. Run the checks in AGENTS.md before pushing. A PR
that finishes a roadmap item sets its Status row in `docs/roadmap.md`.

## Working with AI coding agents

[AGENTS.md](AGENTS.md) has the ground rules agents follow (`CLAUDE.md` points to it). Roadmap
items are implemented by background workers, one issue per worktree and PR, coordinated with
the maintainer's `implement` skill (from a personal agent playbook, configured in
[.claude/workflow.yml](.claude/workflow.yml)), which also reviews every PR.
