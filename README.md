# drum-midi-converter

Converts drum MIDI files between the note maps of popular drum libraries
(GetGood Drums, Toontrack Superior/EZdrummer, RS Drums, General MIDI, ...),
on desktop (Windows, macOS, Linux) and on the web.

What it does: [SPEC.md](SPEC.md). Plan and status: [docs/roadmap.md](docs/roadmap.md).
Design decisions: [ADR.md](ADR.md).

## Installation

Download the file for your system from the
[releases page](https://github.com/sitzriese89/drum-midi-converter/releases):

| System | Desktop app | Command line tool |
|---|---|---|
| Windows (x64) | `..._x64-setup.exe` | `...-cli_..._x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon | `..._aarch64.dmg` | `...-cli_..._aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `..._x64.dmg` | `...-cli_..._x86_64-apple-darwin.tar.gz` |
| Linux (x64) | `.deb`, `.rpm` or `.AppImage` | `...-cli_..._x86_64-unknown-linux-gnu.tar.gz` |

If there is no release for your system yet, use the web build or build it yourself (see
Development).

The builds are **not signed**, so your system warns about them. Only go on if you downloaded
the file from the releases page above.

- **Windows** shows "Windows protected your PC". Choose *More info*, then *Run anyway*. If
  Smart App Control is on, Windows 11 can block the installer without offering that choice.
- **macOS**: drag the app to Applications and open it once. macOS says that it can't check the
  app for malware. Close the message, open *System Settings → Privacy & Security*, scroll down
  and choose *Open Anyway*. The command line tool is blocked the same way; to clear it, run
  `xattr -d com.apple.quarantine drum-midi-converter-cli`.
- **Linux** doesn't ask. Install the package with `sudo apt install ./<file>.deb` or
  `sudo dnf install ./<file>.rpm`, or make the AppImage executable (`chmod +x`) and run it.
  The app needs glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40).

The command line tool is a single program: unpack it and run `drum-midi-converter-cli --help`.

## Layout

```
crates/
  drum-map/        # Pure Rust core: MIDI parsing, map matching, conversion, report
  drum-map-wasm/   # wasm-bindgen bindings exposing drum-map to JS/TS
  drum-map-cli/    # Headless CLI binary
app/               # Svelte + TypeScript + Vite frontend
  src-tauri/       # Tauri 2 shell (filesystem only)
data/maps/         # Built-in drum maps (TOML), embedded into the binary
```

## Development

```
cargo build
cargo test
cargo run -p drum-map-cli -- --help
```

Frontend (needs Node 24, pnpm and the `wasm32-unknown-unknown` Rust target):

```
cd app
pnpm install
pnpm dev           # web build in the browser, http://localhost:1420
pnpm tauri dev     # desktop app
pnpm test          # WASM build + vitest
pnpm build         # static web build in app/dist/ (relative paths: host it anywhere)
```

The desktop and web builds share one frontend. On the web, MIDI files come in through
the file picker or a drop and leave as a browser download (no drag-out to a DAW), and
user maps are kept in the browser's localStorage, so export a map to keep a copy.

Pushing a `v*` tag deploys the web build to GitHub Pages (`.github/workflows/web.yml`) and
builds the desktop app and the CLI for a draft GitHub release
(`.github/workflows/release.yml`). See "How to release" in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT / Apache-2.0, at your option. See LICENSE-MIT and LICENSE-APACHE.
