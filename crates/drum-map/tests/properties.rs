//! Property tests over generated input (SPEC §2.5).

use std::sync::LazyLock;

use drum_map::convert::build_mapping;
use drum_map::midi::DRUM_CHANNEL;
use drum_map::report::NoteRow;
use drum_map::{
    ConvertOptions, DrumMap, FallbackRuleInput, NoteInput, Resolution, catalog, convert_maps,
};
use midly::num::{u4, u7, u14, u15, u24, u28};
use midly::{
    Format, Header, MetaMessage, MidiMessage, PitchBend, Smf, Timing, Track, TrackEvent,
    TrackEventKind,
};
use proptest::collection::{hash_map, vec};
use proptest::prelude::*;
use proptest::sample::select;

static MAPS: LazyLock<Vec<DrumMap>> = LazyLock::new(|| catalog().unwrap());

fn data_byte() -> impl Strategy<Value = u7> {
    (0u8..128).prop_map(u7::new)
}

/// Note-on (velocity 0 included, often) or note-off.
fn note(channel: impl Strategy<Value = u4>) -> impl Strategy<Value = TrackEventKind<'static>> {
    let vel = prop_oneof![1 => Just(u7::new(0)), 4 => data_byte()];
    (channel, data_byte(), vel, any::<bool>()).prop_map(|(channel, key, vel, on)| {
        let message = if on {
            MidiMessage::NoteOn { key, vel }
        } else {
            MidiMessage::NoteOff { key, vel }
        };
        TrackEventKind::Midi { channel, message }
    })
}

/// Everything a track can hold besides notes and its end.
fn other_event() -> impl Strategy<Value = TrackEventKind<'static>> {
    let message = prop_oneof![
        (data_byte(), data_byte())
            .prop_map(|(controller, value)| MidiMessage::Controller { controller, value }),
        data_byte().prop_map(|program| MidiMessage::ProgramChange { program }),
        data_byte().prop_map(|vel| MidiMessage::ChannelAftertouch { vel }),
        (data_byte(), data_byte()).prop_map(|(key, vel)| MidiMessage::Aftertouch { key, vel }),
        (0u16..0x4000).prop_map(|bend| MidiMessage::PitchBend {
            bend: PitchBend(u14::new(bend)),
        }),
    ];
    let channel = prop_oneof![Just(DRUM_CHANNEL), (0u8..16).prop_map(u4::new)];
    let bytes = select(vec![&b""[..], b"verse", b"Drums", b"\x7e\x7f\x09\x01\xf7"]);
    prop_oneof![
        3 => (channel, message)
            .prop_map(|(channel, message)| TrackEventKind::Midi { channel, message }),
        1 => (1u32..0x100_0000)
            .prop_map(|t| TrackEventKind::Meta(MetaMessage::Tempo(u24::new(t)))),
        1 => Just(TrackEventKind::Meta(MetaMessage::TimeSignature(7, 3, 24, 8))),
        1 => bytes.clone().prop_map(|b| TrackEventKind::Meta(MetaMessage::Marker(b))),
        1 => bytes.clone().prop_map(|b| TrackEventKind::Meta(MetaMessage::TrackName(b))),
        1 => bytes.clone().prop_map(|b| TrackEventKind::Meta(MetaMessage::Text(b))),
        1 => bytes.prop_map(TrackEventKind::SysEx),
    ]
}

/// A drum track, a track on other channels, or one that mixes them.
fn track() -> impl Strategy<Value = Track<'static>> {
    let any_channel = prop_oneof![Just(DRUM_CHANNEL), (0u8..16).prop_map(u4::new)].boxed();
    let channels = select(vec![
        Just(DRUM_CHANNEL).boxed(),
        Just(u4::new(0)).boxed(),
        any_channel,
    ]);
    channels.prop_flat_map(|channel| {
        let event = prop_oneof![3 => note(channel), 1 => other_event()];
        // Deltas are often 0 (chords) and sometimes long.
        let delta = prop_oneof![Just(0u32), 1u32..1000, 100_000u32..200_000];
        (vec((delta.clone(), event), 0..24), delta).prop_map(|(events, end)| {
            let end = (end, TrackEventKind::Meta(MetaMessage::EndOfTrack));
            events
                .into_iter()
                .chain([end])
                .map(|(delta, kind)| TrackEvent {
                    delta: u28::new(delta),
                    kind,
                })
                .collect()
        })
    })
}

/// A format 0 or format 1 file.
fn smf_bytes() -> impl Strategy<Value = Vec<u8>> {
    let tracks = prop_oneof![
        track().prop_map(|track| (Format::SingleTrack, vec![track])),
        vec(track(), 1..5).prop_map(|tracks| (Format::Parallel, tracks)),
    ];
    (tracks, 1u16..0x8000).prop_map(|((format, tracks), ticks)| {
        let header = Header::new(format, Timing::Metrical(u15::new(ticks)));
        let mut bytes = Vec::new();
        Smf { header, tracks }.write_std(&mut bytes).unwrap();
        bytes
    })
}

fn resolution() -> impl Strategy<Value = Resolution> {
    prop_oneof![
        Just(Resolution::Keep),
        Just(Resolution::Drop),
        (0u8..128).prop_map(Resolution::Reassign),
    ]
}

/// Default resolution plus per-note picks.
fn options() -> impl Strategy<Value = ConvertOptions> {
    (resolution(), hash_map(0u8..128, resolution(), 0..40)).prop_map(|(resolution, per_note)| {
        ConvertOptions {
            resolution,
            per_note,
        }
    })
}

/// Notes are there, and all of them are on the drum channel (ADR-007).
fn is_drum(track: &Track<'_>) -> bool {
    let channels: Vec<u4> = track
        .iter()
        .filter_map(|event| note_of(event.kind).map(|(channel, ..)| channel))
        .collect();
    !channels.is_empty() && channels.iter().all(|c| *c == DRUM_CHANNEL)
}

/// `(channel, key, velocity, is note-on)` of a note event.
fn note_of(kind: TrackEventKind<'_>) -> Option<(u4, u8, u8, bool)> {
    match kind {
        TrackEventKind::Midi { channel, message } => match message {
            MidiMessage::NoteOn { key, vel } => Some((channel, key.as_int(), vel.as_int(), true)),
            MidiMessage::NoteOff { key, vel } => Some((channel, key.as_int(), vel.as_int(), false)),
            _ => None,
        },
        _ => None,
    }
}

/// The events of a track with their absolute time, in order.
fn timed<'a>(track: &Track<'a>) -> Vec<(u64, TrackEventKind<'a>)> {
    track
        .iter()
        .scan(0u64, |time, event| {
            *time += u64::from(event.delta.as_int());
            Some((*time, event.kind))
        })
        .collect()
}

/// Polyphonic aftertouch belongs to a note: what happens to it on a drum
/// track is not part of these properties.
fn is_aftertouch(kind: &TrackEventKind<'_>) -> bool {
    matches!(
        kind,
        TrackEventKind::Midi {
            message: MidiMessage::Aftertouch { .. },
            ..
        }
    )
}

fn with_key(kind: TrackEventKind<'_>, new: u8) -> TrackEventKind<'_> {
    let TrackEventKind::Midi {
        channel,
        mut message,
    } = kind
    else {
        return kind;
    };
    if let MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } = &mut message {
        *key = u7::new(new);
    }
    TrackEventKind::Midi { channel, message }
}

fn check_there_and_back(bytes: &[u8], from: &DrumMap, to: &DrumMap) -> Result<(), TestCaseError> {
    let options = ConvertOptions::default();
    let (there, report) = convert_maps(bytes, from, to, &options).unwrap();
    let (back, back_report) = convert_maps(&there, to, from, &options).unwrap();
    let pair = format!("{} -> {}", from.id, to.id);
    // The way back is exact too.
    let exact = |r: &&NoteRow| !r.lossy && !r.unmapped;
    for row in report.rows.iter().filter(exact) {
        let target = row.target_note.unwrap();
        let back = back_report.rows.iter().find(|r| r.source_note == target);
        prop_assert!(back.iter().all(exact), "{}: {:?}", pair, back);
    }
    let mapping = build_mapping(from, to, None);
    let input = Smf::parse(bytes).unwrap();
    let back = Smf::parse(&back).unwrap();
    for (before, after) in input.tracks.iter().zip(&back.tracks) {
        prop_assert_eq!(before.len(), after.len(), "{}", pair);
        for (a, b) in before.iter().zip(after) {
            prop_assert_eq!(a.delta, b.delta, "{}", pair);
            let exact = note_of(a.kind)
                .is_some_and(|(_, key, ..)| mapping.get(&key).is_some_and(|m| !m.lossy));
            if exact || (!is_drum(before) && !is_aftertouch(&a.kind)) {
                prop_assert_eq!(a.kind, b.kind, "{}", pair);
            }
        }
    }
    Ok(())
}

/// Every built-in pair, with a drum track that plays every note.
#[test]
fn every_exact_note_comes_back() {
    let track: Track = (0u8..128)
        .flat_map(|key| {
            let key = u7::new(key);
            let vel = u7::new(100);
            [
                MidiMessage::NoteOn { key, vel },
                MidiMessage::NoteOff { key, vel },
            ]
        })
        .map(|message| TrackEventKind::Midi {
            channel: DRUM_CHANNEL,
            message,
        })
        .chain([TrackEventKind::Meta(MetaMessage::EndOfTrack)])
        .map(|kind| TrackEvent {
            delta: u28::new(10),
            kind,
        })
        .collect();
    let header = Header::new(Format::SingleTrack, Timing::Metrical(u15::new(480)));
    let mut bytes = Vec::new();
    let tracks = vec![track];
    Smf { header, tracks }.write_std(&mut bytes).unwrap();
    for from in MAPS.iter() {
        for to in MAPS.iter() {
            check_there_and_back(&bytes, from, to).unwrap();
        }
    }
}

proptest! {
    /// Only the key of a drum note changes, and only a dropped note goes
    /// away. Header, tracks, timing, order and all other events stay.
    #[test]
    fn conversion_preserves_everything_but_drum_keys(
        bytes in smf_bytes(),
        from in 0..MAPS.len(),
        to in 0..MAPS.len(),
        options in options(),
    ) {
        let (from, to) = (&MAPS[from], &MAPS[to]);
        let mapping = build_mapping(from, to, None);
        // The new key of a drum note, `None` when it is dropped.
        let target = |key: u8| {
            let choice = match options.per_note.get(&key) {
                Some(&pick) => pick,
                None => match mapping.get(&key) {
                    Some(mapped) => return Some(mapped.target),
                    None => options.resolution,
                },
            };
            match choice {
                Resolution::Keep => Some(key),
                Resolution::Drop => None,
                Resolution::Reassign(note) => Some(note),
            }
        };

        let (out_bytes, _) = convert_maps(&bytes, from, to, &options).unwrap();
        let input = Smf::parse(&bytes).unwrap();
        let output = Smf::parse(&out_bytes).unwrap();
        prop_assert_eq!(output.header, input.header);
        prop_assert_eq!(output.tracks.len(), input.tracks.len());
        for (before, after) in input.tracks.iter().zip(&output.tracks) {
            if !is_drum(before) {
                prop_assert_eq!(after, before);
                continue;
            }
            let expected: Vec<_> = timed(before)
                .into_iter()
                .filter_map(|(time, kind)| match note_of(kind) {
                    Some((_, key, ..)) => Some((time, with_key(kind, target(key)?))),
                    None => Some((time, kind)),
                })
                .filter(|(_, kind)| !is_aftertouch(kind))
                .collect();
            let mut found = timed(after);
            found.retain(|(_, kind)| !is_aftertouch(kind));
            prop_assert_eq!(found, expected);
        }
    }

    /// A -> B -> A gives back every note that is not LOSSY (or unmapped) on
    /// the way. Every pair and note is checked by
    /// `every_exact_note_comes_back`; this is the same over generated files.
    #[test]
    fn there_and_back_is_lossless_for_exact_notes(
        bytes in smf_bytes(),
        from in 0..MAPS.len(),
        to in 0..MAPS.len(),
    ) {
        check_there_and_back(&bytes, &MAPS[from], &MAPS[to])?;
    }

    /// Whatever the editor accepts is saved as TOML that loads again, with
    /// nothing changed (the file of a user map, SPEC §3.4).
    #[test]
    fn a_saved_user_map_loads_again(
        name in ".{1,12}",
        vendor in ".{1,12}",
        description in proptest::option::of(".{0,12}"),
        notes in hash_map(
            select(vec!["kick.1", "snare.center", "hihat.open.2.edge", "crash.1.mute.2"]),
            (0u8..128, "[^ \t\r\n].{0,8}"),
            1..4,
        ),
        rule in any::<bool>(),
    ) {
        let notes: Vec<NoteInput> = notes
            .into_iter()
            .map(|(tag, (note, name))| NoteInput { note, name, tag: tag.into() })
            .collect();
        let rules: Vec<FallbackRuleInput> = rule
            .then(|| FallbackRuleInput { from: "crash.2".into(), to: "crash".into() })
            .into_iter()
            .collect();
        let built = DrumMap::build(
            "my-kit", &name, &vendor, description.as_deref(), &notes, &rules,
        );
        // Two notes on one number, or a blank name, are refused.
        prop_assume!(built.is_ok());
        let map = built.unwrap();
        let text = map.to_toml();
        let loaded = DrumMap::from_toml(&text);
        prop_assert!(loaded.is_ok(), "{:?}\n{}", loaded, text);
        prop_assert_eq!(format!("{:?}", loaded.unwrap()), format!("{:?}", map));
    }
}
