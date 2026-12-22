# Tag taxonomy (ADR-001 vocabulary)

Canonical semantic articulation tags for all drum maps. Every map file uses
these; new concepts extend the list, they don't invent parallel names.
Segments: lowercase ascii alphanumerics plus `-`, joined by `.`
(most general → most specific).

## Principles

- **One tag per note, unique within a map** (enforced at parse time).
  Duplicate triggers of the same articulation (common in Toontrack maps) get
  a numeric suffix: `snare.center.2`, `snare.center.3`, … The un-suffixed
  tag marks the primary note (the GM-style one when there is a choice).
- **Parent-walk friendliness.** Structure tags so dropping the last segment
  yields a musically sensible less-specific articulation:
  `hihat.open.3.tip` → `hihat.open.3` → `hihat.open` → `hihat`.
  `crash.2.mute` → `crash.2` → `crash`.
- GM (gm.toml) intentionally uses bare/pitched tags (`hihat.open`,
  `tom.high`, `crash.1`) — it is the floor every ladder collapses toward.

## Families and tags

### Kick
`kick.1` (main), `kick.2` (alt), `kick.3` …, `kick.left` (left beater),
`kick.acoustic` (GM 35).

### Snare
`snare.center` (main hit), `snare.2` (second snare drum),
`snare.side` (side snare), `snare.rimshot`, `snare.rim`, `snare.sidestick`,
`snare.flam`, `snare.ruff`, `snare.off` (snares off),
`snare.electric` (GM 40; GM 38 "Acoustic Snare" uses the canonical
`snare.center`).
Duplicate triggers: `snare.center.2`, `snare.sidestick.2`, …

### Toms
`tom.rack.1..n` (1 = smallest/highest), `tom.floor.1..n` (1 = smallest floor).
Articulations: `tom.rack.2.rim`, `tom.floor.1.rimshot`.
Duplicates: `tom.floor.1.2`.
GM keeps pitched names: `tom.high`, `tom.mid-high`, `tom.mid-low`,
`tom.low`, `tom.floor.high`, `tom.floor.low`.

### Hi-hat
Openness ladder (tight < closed < loose < open 1..n):
`hihat.tight.tip`, `hihat.tight.edge`,
`hihat.closed.tip`, `hihat.closed.edge`, `hihat.closed.bell`,
`hihat.loose.tip`, `hihat.loose.edge`, `hihat.loose.bell`,
`hihat.open.N.tip` / `.edge` / `.bell` (N = 1..5),
`hihat.open.N` (maps without tip/edge split, e.g. GGD).
Pedal: `hihat.pedal`, `hihat.pedal.splash`.
CC-driven hats: `hihat.cc` (single note, GGD), `hihat.cc.tip`,
`hihat.cc.edge`, `hihat.cc.bell`.
Aux/second hat: `hihat.aux.1.<ladder tag>` (e.g. `hihat.aux.1.closed.tip`).
GM floor: `hihat.closed`, `hihat.open`, `hihat.pedal`.

### Ride
`ride.1` (main bow), `ride.2`, `ride.bow`, `ride.bow.tip`, `ride.edge`,
`ride.bell`, `ride.bell.tip`, `ride.mute`.

### Crashes
`crash.1..n`, articulations `crash.N.mute`, `crash.N.bow`,
`crash.N.bow.tip`, `crash.N.bell`, `crash.N.bell.tip`.
GM variants: `crash.chinese`, `crash.splash` (GM map only — real maps use
the `china` / `splash` families below).

### China / Splash / Stack / Bell (dedicated cymbals)
`china.1..n`, `china.N.mute`, `china.N.bow`, `china.N.bow.tip`,
`china.N.bell`, `china.N.bell.tip`.
`splash.1..n`, `splash.N.mute`.
`stack.1..n`, `stack.N.mute`.
`bell.1..n` (dedicated bell cymbal, not a ride bell), `bell.N.mute`.

### Percussion / extras
`clap.1`, `shaker.1`, `percussion.tambourine`, `percussion.cowbell`,
`percussion.1` (generic, SD3), plus the GM-only names already in gm.toml.

## Tag list

Every tag a built-in map uses, checked by `cargo test`: a new articulation is added here.
`N` stands for a number from 1 up. A duplicate trigger may add a number from 2 up to any of
these (`snare.center.2`, `crash.4.bow.tip.2`).

```tags
kick.N kick.left kick.acoustic

snare.center snare.2 snare.side snare.rimshot snare.rim snare.sidestick
snare.flam snare.ruff snare.off snare.electric

tom.rack.N tom.rack.N.rim tom.rack.N.rimshot
tom.floor.N tom.floor.N.rim tom.floor.N.rimshot
tom.high tom.mid-high tom.mid-low tom.low tom.floor.high tom.floor.low

hihat.tight hihat.tight.tip hihat.tight.edge
hihat.closed hihat.closed.tip hihat.closed.edge hihat.closed.bell
hihat.loose hihat.loose.tip hihat.loose.edge hihat.loose.bell
hihat.open hihat.open.N hihat.open.N.tip hihat.open.N.edge hihat.open.N.bell
hihat.pedal hihat.pedal.splash
hihat.cc hihat.cc.tip hihat.cc.edge hihat.cc.bell
hihat.aux.N.tight.tip hihat.aux.N.tight.edge
hihat.aux.N.closed hihat.aux.N.closed.tip hihat.aux.N.closed.edge
hihat.aux.N.open.N

ride.N ride.bow ride.bow.tip ride.edge ride.bell ride.bell.tip ride.mute

crash.N crash.N.mute crash.N.bow crash.N.bow.tip crash.N.bell crash.N.bell.tip
crash.chinese crash.splash

china.N china.N.mute china.N.bow china.N.bow.tip china.N.bell china.N.bell.tip
splash.N splash.N.mute
stack.N stack.N.mute
bell.N bell.N.mute

clap.N shaker.N
percussion.N percussion.tambourine percussion.cowbell percussion.cabasa
percussion.claves percussion.maracas percussion.vibraslap
bongo.high bongo.low
conga.high.mute conga.high.open conga.low
timbale.high timbale.low
agogo.high agogo.low
whistle.short whistle.long
guiro.short guiro.long
woodblock.high woodblock.low
cuica.mute cuica.open
triangle.mute triangle.open
```

## Fallbacks

What to try when the target map lacks a tag is one shared table for all source maps,
[`data/fallbacks.toml`](../data/fallbacks.toml): the substitutes on the same instrument, best
first (`to`), then those on another one (`otherwise`). The file explains its format. The
reasons are in ADR-008, the exact search order in `crates/drum-map/src/convert.rs`.

- Substitutes chain, the fewest steps win, and every one is reported as LOSSY.
- Dropping the last segment (`crash.2.mute` → `crash.2`) is always a step, so mutes, strike
  positions and numbered duplicates need no rule.
- A new instrument or articulation gets its rules in the shared table together with its tag
  here.

What the table decides, per family:

| Missing | Substitutes, best first |
|---|---|
| kick | `kick.1` |
| snare | `snare.center`; rim clicks and side sticks stand in for each other first |
| tom | the nearest rack or floor tom (GM's pitched names count as those), then rack for floor and the reverse |
| hi-hat | the nearest openness, then the other strikes; loose counts as the least open level; pedal and CC hats → closed; aux hat → the main hat |
| ride | `ride.1` / `ride.bow` |
| crash | two numbers down (3 → 1, 4 → 2), then the nearest |
| china, splash | another of its kind (in GM `crash.chinese` / `crash.splash`), then a crash |
| stack | another stack, then a china, then a crash |
| bell | another bell, then the ride bell |
| percussion | none: unmapped unless the target has the tag |

A map's own `[[fallback.rules]]` are tried before the table. Use them only where that one
map's layout calls for something else (EZdrummer 3 has two).
