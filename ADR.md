# ADR — drum-midi-converter

Architecture decisions, newest first. Q-IDs trace to the design interview
summarized in SPEC.md.

## ADR-001 — Semantic-tag matching instead of N×N pair tables (Q9)

Each note in each drum map carries a semantic articulation tag
(`hihat.closed.edge`, `snare.rimshot`, ...). Conversions are derived by
matching tags, with small curated per-pair override tables only where the
generic fallback is wrong.

Rationale: with 7 built-in maps, hand-authoring every directed pair means
42 tables — a maintenance trap. Tag matching makes the Nth map cost O(1)
tables instead of O(N), and custom user maps (Q6) get conversions to every
built-in for free.

Note: a tag's dot-separated segments may themselves contain hyphens
(e.g. `tom.mid-low`).

## ADR-002 — Pure Rust core compiled to WASM; Tauri is filesystem-only (Q7)

Mirrors chords-and-scales: `crates/drum-map` holds all logic, compiled to
WASM and called directly from the Svelte frontend, including inside the
Tauri shell. Tauri commands exist only for reading/writing files and
persisting user data.

Rationale: the web build then needs only a different filesystem layer;
logic is tested once, in Rust; the same core powers the CLI.

## ADR-003 — Detection is a hint, not a decision (Q1)

Source map is chosen by the user from a dropdown. A heuristic note-usage
hint ("looks like GGD Invasion") and a mismatch warning help catch wrong
picks, but the app never silently decides. Full auto-detection is a stretch
goal.

Rationale: detection can be wrong; silent wrongness in a conversion tool
corrupts user work.

## ADR-004 — Unmapped notes are kept, not dropped (Q3)

Notes with no mapping entry pass through unchanged by default and are listed
in the report with per-note keep/drop/reassign overrides.

Rationale: silent data loss is worse than a visible warning; the report is
where wrong source-map picks are caught.

## ADR-005 — Fallbacks are documented and reported (Q2)

Where the target map lacks an articulation, a documented per-family rule
applies (e.g. collapse hi-hat openness levels). Every firing appears in the
report as LOSSY.

Rationale: lossy conversions must never be silent.

## ADR-006 — Velocities pass through in v1 (Q11)

No velocity remapping in v1; per-pair velocity curves are a high-priority
v1.x feature needing per-library data and a curve UI.

## ADR-007 — midly for MIDI I/O; non-drum data preserved

Parsing/serialization via `midly`. SMF format type, tempo map, time
signatures, markers and all non-note events are preserved; only note events
on converted drum tracks change.

## ADR-008 — One shared, chaining fallback table (amends ADR-005)

Fallback rules used to live in each source map and did not chain, so
ordinary kit pieces stayed unmapped although the target had a close one, and
every new or user-made map needed its own copy of the rules. Now one table,
`data/fallbacks.toml`, applies to every source map.

- **Search.** From the source tag outwards, fewest steps first; list order
  settles ties. Each tag is visited once, so cycles are harmless. Other
  instruments (`otherwise` in the table) are tried only when nothing on the
  same instrument matches, and the bare family name last.
- **A map's own rules** are still possible and are tried before the shared
  ones for the same tag. They are for quirks of that map's layout only.
- **Order inside a family.** The nearest number, the lower one on a tie:
  toms and hi-hat openness are scales. Crashes, chinas, splashes and stacks
  are not; they step down by two first (3 → 1, 4 → 2), so a part that
  alternates between two cymbals still does on a kit with only two.
- **GM names.** `crash.chinese` and `crash.splash` are a china and a splash,
  and the pitched toms are rack and floor toms. Both directions count as the
  same instrument.
- **Mutes** stay on their cymbal if the target has it, muted or not;
  otherwise they stay muted on the substitute.
- **Rimshot → center**, not side stick: it is the loud backbeat, and a side
  stick is a quiet click.
- **Between instruments:** china → crash, splash → crash, stack → china →
  crash (a stack is short and trashy), bell → ride bell, floor tom ↔ rack
  tom. An aux hat is a hi-hat: the main hat at the same openness is as close
  as a neighbouring stroke on the aux hat. Kick, snare, hi-hat, ride and
  crash have no substitute on another instrument, and percussion has none at
  all: unmapped (ADR-004) is more honest than a different drum.
- **LOSSY** is every match other than the source tag itself. That now
  includes per-pair overrides, which were reported as exact: an override
  picks a better substitute, but still a different articulation.

Rationale: a new map costs only its tags again (ADR-001), user maps get the
same quality as built-in ones, and each musical choice is made once, in
data.

## ADR-009 — User maps are passed to the core with every call (Q6)

The core and the WASM module keep no state and read no files (ADR-002), so
every call that names maps by id also takes the user's own maps as TOML text.
The core parses them and appends them to the built-in catalog
(`catalog_with`). The frontend passes what is stored; it doesn't parse, look
up or merge maps itself.

Ids are unique in the extended catalog. The ids of built-in maps are reserved:
the editor refuses to save a map under one, and a stored map that has one
anyway (copied by hand, saved before this rule, or taken by a built-in added
later) is listed in the editor with the reason and isn't offered for
converting. The core treats a taken id or a broken user map as an error, never
as something to skip.

The CLI takes a path to a `.toml` file in place of an id. A path is explicit,
so that file is used even when its id is that of a built-in map.

Rationale: a user map shadowing a built-in would silently change conversions
the user knows; a registry inside the WASM module would be a second copy of
the stored maps that can go stale. Parsing a few small TOML files per call is
cheap.

## ADR-010 — Release builds are unsigned for now (Q12)

A `v*` tag builds the desktop app and the CLI and attaches them to a draft
GitHub release, which a person tries and publishes. The files carry no
developer signature and are not notarized. The macOS app gets an ad-hoc
signature, which needs no certificate: Apple silicon refuses downloaded apps
without any signature.

Rationale: signing needs paid developer accounts and secrets in the
repository, and shouldn't hold up the first installable builds. The cost is
a warning on Windows and macOS at the first start; the README says what it
looks like. Signing can be added to the build job later without changing the
rest of the workflow.

## ADR-011 — Polyphonic aftertouch follows its note (amends ADR-007)

E-kits choke a cymbal by sending polyphonic aftertouch on the cymbal's note.
ADR-007 let only note events change, so a converted choke stayed on the old
note and no longer reached the cymbal.

- **Aftertouch follows its note** on converted drum tracks: the same mapping
  and the same keep, drop or reassign choice. A dropped one hands its delta
  time to the next event. It is not a hit: it adds no report row or count and
  doesn't make a track a drum track. Channel aftertouch names no note and
  stays.
- **Notes merged onto one target** (crash and splash → one crash) keep every
  event, in order. Their note-ons and note-offs can then overlap, also two
  note-ons on one tick, and a choke of either one chokes the target.

Rationale: both hits and both chokes were played, and removing any would lose
data silently (ADR-004). Drum instruments play their samples one-shot, so
overlapping pairs of one note don't cut each other off; rewriting them would
change timing for nothing.
