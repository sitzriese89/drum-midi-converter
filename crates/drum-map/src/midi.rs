//! MIDI I/O via `midly` (ADR-007, ADR-011).
//!
//! Parse SMF bytes, rewrite note events and their polyphonic aftertouch on
//! drum tracks, preserve everything
//! else: format type, timing (division), tempo/time-sig/meta events,
//! markers, SysEx, non-drum tracks, and event order within each track.
//!
//! A track is a *drum track* when it contains note events and all of them
//! are on channel 10 (index 9, `DRUM_CHANNEL`) — the GM percussion channel.
//! A note-on with velocity 0 is treated as note-off (SMF convention) for
//! mapping purposes; when serialized it keeps its original note-on status so
//! the byte shape of the file is preserved.
//!
//! Polyphonic aftertouch (a cymbal choke) goes where its note goes: mapped,
//! kept, reassigned or dropped. It is not a hit, so it never adds to the
//! report, and it doesn't make a track a drum track. Channel aftertouch names
//! no note and is left alone. Source notes that share a target keep all their
//! events in order, even where their note-ons and note-offs then overlap.
//!
//! Unmapped notes follow the [`Resolution`] policy (ADR-004): by default
//! they pass through unchanged and are listed in the report.

use std::collections::HashMap;

use midly::{
    MidiMessage, Smf, Track, TrackEvent, TrackEventKind,
    num::{u4, u7, u28},
};
use thiserror::Error;

use crate::convert::{ConvertOptions, MappedNote, Resolution, build_mapping};
use crate::map::DrumMap;
use crate::overrides::OverrideTable;
use crate::report::{NoteRow, Report};

/// GM percussion channel, index 9 (channel 10 in 1-based convention).
pub const DRUM_CHANNEL: u4 = u4::new(9);

#[derive(Debug, Error)]
pub enum MidiError {
    #[error("invalid SMF data: {0}")]
    Parse(#[from] midly::Error),
    #[error("failed to serialize SMF: {0}")]
    Write(#[from] std::io::Error),
    #[error("unknown map id {id:?}")]
    UnknownMap { id: String },
    #[error("catalog error: {0}")]
    Catalog(#[from] crate::catalog::CatalogError),
}

/// Everything needed to rewrite one drum track: the tag-derived note mapping
/// plus the options governing unmapped notes.
#[derive(Debug, Clone)]
pub struct NoteResolution {
    /// Tag-derived note-number mapping (exact + override + fallbacks).
    pub mapping: HashMap<u8, MappedNote>,
    /// Options for unmapped notes.
    pub options: ConvertOptions,
}

impl NoteResolution {
    /// Target note for a mapped source note.
    pub fn target(&self, note: u8) -> Option<u8> {
        self.mapping.get(&note).map(|m| m.target)
    }

    /// Whether the source note has no mapping entry.
    pub fn is_unmapped(&self, note: u8) -> bool {
        !self.mapping.contains_key(&note)
    }

    /// Effective resolution for an unmapped source note.
    pub fn resolution_for(&self, note: u8) -> Resolution {
        self.options.resolution_for(note)
    }

    /// Output note number for a source note, or `None` to drop it.
    ///
    /// An explicit per-note override wins over the tag mapping, so lossy
    /// (and exact) rows can be overridden too (SPEC §4.3); notes without an
    /// entry follow the mapping, and unmapped notes the resolution policy.
    fn output(&self, note: u8) -> Option<u8> {
        match self.options.explicit_resolution(note) {
            Some(Resolution::Keep) => Some(note),
            Some(Resolution::Drop) => None,
            Some(Resolution::Reassign(n)) => Some(n),
            None => match self.mapping.get(&note) {
                Some(m) => Some(m.target),
                None => match self.resolution_for(note) {
                    Resolution::Keep => Some(note),
                    Resolution::Drop => None,
                    Resolution::Reassign(n) => Some(n),
                },
            },
        }
    }
}

/// True when the track contains note events and every one is on the drum
/// channel. Tracks with no note events at all are never drum tracks.
pub fn is_drum_track(track: &Track<'_>) -> bool {
    let mut has_note = false;
    for event in track {
        if let TrackEventKind::Midi { channel, message } = event.kind {
            if matches!(
                message,
                MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. }
            ) && channel != DRUM_CHANNEL
            {
                return false;
            }
            if matches!(
                message,
                MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. }
            ) {
                has_note = true;
            }
        }
    }
    has_note
}

/// Rewrite all note events and polyphonic aftertouch on drum tracks according
/// to `resolution`.
///
/// Non-drum tracks and all other events pass through untouched; event order
/// and delta timing are preserved (dropped events donate their delta to the
/// following event; a dropped tail keeps the track length via a trailing
/// EndOfTrack).
pub fn rewrite_notes(
    smf_bytes: &[u8],
    resolution: &NoteResolution,
) -> Result<(Vec<u8>, Report), MidiError> {
    let smf = Smf::parse(smf_bytes)?;
    let mut report = Report::default();
    let mut tracks: Vec<Track> = Vec::with_capacity(smf.tracks.len());
    for track in &smf.tracks {
        let drum = is_drum_track(track);
        let mut new_track: Track = Vec::with_capacity(track.len());
        let mut pending_delta: u28 = u28::new(0);
        for event in track {
            let rewritten = if drum {
                match event.kind {
                    TrackEventKind::Midi { channel, message } if channel == DRUM_CHANNEL => {
                        match message {
                            MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                                let src = key.as_int();
                                match report.rows.iter_mut().find(|r| r.source_note == src) {
                                    Some(row) => row.hit_count += 1,
                                    None => report.rows.push(NoteRow {
                                        source_note: src,
                                        source_name: String::new(),
                                        hit_count: 1,
                                        target_note: None,
                                        target_name: None,
                                        lossy: false,
                                        unmapped: resolution.is_unmapped(src),
                                    }),
                                }
                                resolution.output(src).map(|target| TrackEventKind::Midi {
                                    channel,
                                    message: MidiMessage::NoteOn {
                                        key: u7::new(target),
                                        vel,
                                    },
                                })
                            }
                            MidiMessage::NoteOff { key, vel } => {
                                let src = key.as_int();
                                resolution.output(src).map(|target| TrackEventKind::Midi {
                                    channel,
                                    message: MidiMessage::NoteOff {
                                        key: u7::new(target),
                                        vel,
                                    },
                                })
                            }
                            // Velocity-0 note-on = note-off (SMF convention).
                            // Kept as NoteOn so the byte shape is preserved.
                            MidiMessage::NoteOn { key, vel } => {
                                let src = key.as_int();
                                resolution.output(src).map(|target| TrackEventKind::Midi {
                                    channel,
                                    message: MidiMessage::NoteOn {
                                        key: u7::new(target),
                                        vel,
                                    },
                                })
                            }
                            MidiMessage::Aftertouch { key, vel } => resolution
                                .output(key.as_int())
                                .map(|target| TrackEventKind::Midi {
                                    channel,
                                    message: MidiMessage::Aftertouch {
                                        key: u7::new(target),
                                        vel,
                                    },
                                }),
                            other => Some(TrackEventKind::Midi {
                                channel,
                                message: other,
                            }),
                        }
                    }
                    _ => Some(event.kind),
                }
            } else {
                Some(event.kind)
            };
            match rewritten {
                Some(kind) => {
                    new_track.push(TrackEvent {
                        delta: event.delta + pending_delta,
                        kind,
                    });
                    pending_delta = u28::new(0);
                }
                // Dropped event: hand its delta to the next surviving event.
                None => pending_delta += event.delta,
            }
        }
        if pending_delta > u28::new(0) {
            new_track.push(TrackEvent {
                delta: pending_delta,
                kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
            });
        }
        tracks.push(new_track);
    }

    let out_smf = Smf {
        header: smf.header,
        tracks,
    };
    let mut out = Vec::new();
    out_smf.write_std(&mut out)?;
    Ok((out, report))
}

/// Distinct MIDI note numbers played (velocity > 0 note-ons) on drum tracks.
///
/// Powers the detection heuristic (SPEC §4.1): the WASM bindings and CLI
/// feed this to [`crate::detect::detect`] and to the source-map coverage
/// check. Notes are sorted and deduplicated.
pub fn used_drum_notes(smf_bytes: &[u8]) -> Result<Vec<u8>, MidiError> {
    let smf = Smf::parse(smf_bytes)?;
    let mut used: Vec<u8> = smf
        .tracks
        .iter()
        .filter(|track| is_drum_track(track))
        .flat_map(|track| {
            track.iter().filter_map(|event| match event.kind {
                TrackEventKind::Midi { message, .. } => match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => Some(key.as_int()),
                    _ => None,
                },
                _ => None,
            })
        })
        .collect();
    used.sort_unstable();
    used.dedup();
    Ok(used)
}

/// High-level conversion entry point (SPEC §4.2).
///
/// Takes SMF bytes, the source map, the target map, an optional per-pair
/// override table, and conversion options; returns the converted SMF bytes
/// plus the report.
pub fn convert(
    smf_bytes: &[u8],
    from: &DrumMap,
    to: &DrumMap,
    overrides: Option<&OverrideTable>,
    options: &ConvertOptions,
) -> Result<(Vec<u8>, Report), MidiError> {
    let mapping = build_mapping(from, to, overrides);
    let resolution = NoteResolution {
        mapping,
        options: options.clone(),
    };
    let (bytes, mut report) = rewrite_notes(smf_bytes, &resolution)?;
    for row in &mut report.rows {
        // An explicit per-note override (SPEC §4.3: overrides exist for
        // unmapped AND lossy rows) takes precedence over the tag mapping and
        // is reported like an unmapped row's resolution: keep/drop claim no
        // target (the UI's override state carries the decision), reassign
        // names the chosen target note.
        let explicit = resolution.options.explicit_resolution(row.source_note);
        if let Some(mapped) = resolution.mapping.get(&row.source_note) {
            row.lossy = mapped.lossy;
            row.unmapped = false;
            match explicit {
                Some(Resolution::Reassign(n)) => {
                    row.target_note = Some(n);
                    row.target_name = to.note(n).map(|e| e.name.clone());
                }
                Some(Resolution::Keep) | Some(Resolution::Drop) => {
                    row.target_note = None;
                    row.target_name = None;
                }
                None => {
                    row.target_note = Some(mapped.target);
                    row.target_name = Some(mapped.target_name.clone());
                }
            }
        } else {
            // Unmapped rows never claim a target: `unmapped` already carries
            // the kept-as-is info, so consumers can distinguish "converted
            // to N" from "unmapped (kept / dropped)".
            match resolution.resolution_for(row.source_note) {
                Resolution::Keep | Resolution::Drop => {
                    row.target_note = None;
                    row.target_name = None;
                }
                Resolution::Reassign(n) => {
                    row.target_note = Some(n);
                    row.target_name = to.note(n).map(|e| e.name.clone());
                }
            }
        }
        row.source_name = from
            .note(row.source_note)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| format!("Unknown ({})", row.source_note));
    }
    report.rows.sort_by_key(|r| r.source_note);
    Ok((bytes, report))
}

/// [`convert`] with the override table of the pair, if there is one. Override
/// tables go by map id.
pub fn convert_maps(
    smf_bytes: &[u8],
    from: &DrumMap,
    to: &DrumMap,
    options: &ConvertOptions,
) -> Result<(Vec<u8>, Report), MidiError> {
    let overrides = crate::catalog::override_tables()?
        .into_iter()
        .find(|t| t.from == from.id && t.to == to.id);
    convert(smf_bytes, from, to, overrides.as_ref(), options)
}

/// Id-based convenience wrapper around [`convert_maps`] (SPEC §4.2) for the
/// built-in maps. Errors name the unknown map id.
pub fn convert_by_id(
    smf_bytes: &[u8],
    from_id: &str,
    to_id: &str,
    options: &ConvertOptions,
) -> Result<(Vec<u8>, Report), MidiError> {
    convert_by_id_in(
        smf_bytes,
        &crate::catalog::catalog()?,
        from_id,
        to_id,
        options,
    )
}

/// [`convert_by_id`] over a given set of maps, e.g. the built-ins plus the
/// user's own ([`crate::catalog::catalog_with`]).
pub fn convert_by_id_in(
    smf_bytes: &[u8],
    maps: &[DrumMap],
    from_id: &str,
    to_id: &str,
    options: &ConvertOptions,
) -> Result<(Vec<u8>, Report), MidiError> {
    let find = |id: &str| {
        maps.iter()
            .find(|m| m.id == id)
            .ok_or_else(|| MidiError::UnknownMap { id: id.to_owned() })
    };
    convert_maps(smf_bytes, find(from_id)?, find(to_id)?, options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::map;
    use midly::Timing;
    use midly::num::{u15, u24};

    /// Format-1 SMF: track 0 = tempo/time-sig/marker; track 1 = drums on
    /// channel 10 (incl. a velocity-0 note-on); track 2 = melody on ch 1.
    fn build_smf() -> Vec<u8> {
        let header = midly::Header::new(midly::Format::Parallel, Timing::Metrical(u15::new(480)));
        let track0: Track = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(midly::MetaMessage::Tempo(u24::new(500_000))),
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(midly::MetaMessage::TimeSignature(4, 2, 24, 8)),
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(midly::MetaMessage::Marker(b"verse")),
            },
            TrackEvent {
                delta: u28::new(1920),
                kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
            },
        ];

        let track1: Track = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOn {
                        key: u7::new(36),
                        vel: u7::new(100),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOff {
                        key: u7::new(36),
                        vel: u7::new(64),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOn {
                        key: u7::new(56),
                        vel: u7::new(80),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOff {
                        key: u7::new(56),
                        vel: u7::new(64),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOn {
                        key: u7::new(38),
                        vel: u7::new(0),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
            },
        ];

        let track2: Track = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message: MidiMessage::NoteOn {
                        key: u7::new(60),
                        vel: u7::new(90),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(120),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message: MidiMessage::NoteOff {
                        key: u7::new(60),
                        vel: u7::new(64),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
            },
        ];

        let mut bytes = Vec::new();
        Smf {
            header,
            tracks: vec![track0, track1, track2],
        }
        .write(&mut bytes)
        .unwrap();
        bytes
    }

    fn source_target_maps() -> (DrumMap, DrumMap) {
        let from = map(
            "src",
            &[
                ("Kick", 36, "kick.1"),
                ("Snare", 38, "snare.center"),
                ("Cowbell", 56, "misc.cowbell"),
            ],
        );
        let to = map(
            "dst",
            &[("Kick", 30, "kick.1"), ("Snare", 45, "snare.center")],
        );
        (from, to)
    }

    fn parse_out(bytes: &[u8]) -> Smf<'static> {
        let smf = Smf::parse(bytes).unwrap();
        let tracks = smf
            .tracks
            .iter()
            .map(|track| track.iter().map(|e| e.to_static()).collect::<Vec<_>>())
            .collect();
        Smf {
            header: smf.header,
            tracks,
        }
    }

    #[test]
    fn roundtrip_is_byte_stable_when_unchanged() {
        let smf = build_smf();
        let (from, to) = source_target_maps();
        // Identical maps: every note maps to itself.
        let (out, report) = convert(&smf, &from, &from, None, &ConvertOptions::default()).unwrap();
        assert_eq!(out, smf);
        assert!(report.rows.iter().all(|r| !r.unmapped && !r.lossy));
        let _ = to;
    }

    #[test]
    fn drum_notes_are_rewritten_other_events_byte_identical() {
        let smf = build_smf();
        let (from, to) = source_target_maps();
        let (out, report) = convert(&smf, &from, &to, None, &ConvertOptions::default()).unwrap();
        let parsed = parse_out(&out);
        let orig = parse_out(&smf);
        // Track 0 (meta only) byte-identical event-for-event.
        assert_eq!(parsed.tracks[0], orig.tracks[0]);
        // Track 2 (melody on channel 1) untouched.
        assert_eq!(parsed.tracks[2], orig.tracks[2]);
        // Format and timing preserved.
        assert_eq!(parsed.header.format, midly::Format::Parallel);
        assert_eq!(parsed.header.timing, Timing::Metrical(u15::new(480)));
        // Drums: 36 -> 30, 38 -> 45 (note-on vel 0 rewritten as note-off).
        let drums: Vec<_> = parsed.tracks[1]
            .iter()
            .filter_map(|e| match e.kind {
                TrackEventKind::Midi { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        assert_eq!(drums.len(), 5);
        assert!(matches!(drums[0], MidiMessage::NoteOn { key, .. } if key.as_int() == 30));
        assert!(matches!(drums[1], MidiMessage::NoteOff { key, .. } if key.as_int() == 30));
        assert!(matches!(drums[2], MidiMessage::NoteOn { key, .. } if key.as_int() == 56));
        assert!(
            matches!(drums[4], MidiMessage::NoteOn { key, vel } if key.as_int() == 45 && vel.as_int() == 0)
        );
        // Report.
        let kick = report.rows.iter().find(|r| r.source_note == 36).unwrap();
        assert_eq!(kick.hit_count, 1);
        assert_eq!(kick.source_name, "Kick");
        assert_eq!(kick.target_note, Some(30));
        assert_eq!(kick.target_name.as_deref(), Some("Kick"));
        assert!(!kick.lossy);
        assert!(!kick.unmapped);
        let cowbell = report.rows.iter().find(|r| r.source_note == 56).unwrap();
        assert!(cowbell.unmapped);
        // Unmapped + Keep: no target info — the `unmapped` flag carries the
        // kept-as-is info so consumers can distinguish it from a conversion.
        assert_eq!(cowbell.target_note, None);
        assert_eq!(cowbell.target_name, None);
        assert_eq!(cowbell.hit_count, 1);
    }

    #[test]
    fn mixed_channel_track_is_not_a_drum_track() {
        let smf = parse_out(&build_smf());
        assert!(is_drum_track(&smf.tracks[1]));
        assert!(!is_drum_track(&smf.tracks[2]));
        assert!(!is_drum_track(&smf.tracks[0]));
    }

    #[test]
    fn drop_resolution_removes_unmapped_notes_and_preserves_timing() {
        let smf = build_smf();
        let (from, to) = source_target_maps();
        let opts = ConvertOptions {
            resolution: Resolution::Drop,
            ..Default::default()
        };
        let (out, report) = convert(&smf, &from, &to, None, &opts).unwrap();
        let parsed = parse_out(&out);
        let drums: Vec<_> = parsed.tracks[1]
            .iter()
            .filter_map(|e| match e.kind {
                TrackEventKind::Midi { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        // Only kick + snare note events remain (36 -> 30, 38 -> 45).
        assert_eq!(drums.len(), 3);
        let cowbell = report.rows.iter().find(|r| r.source_note == 56).unwrap();
        assert!(cowbell.unmapped);
        assert_eq!(cowbell.target_note, None);
        // First drum event timing unchanged.
        assert_eq!(parsed.tracks[1][0].delta, u28::new(0));
    }

    #[test]
    fn reassign_resolution_moves_unmapped_notes() {
        let smf = build_smf();
        let (from, to) = source_target_maps();
        let opts = ConvertOptions {
            resolution: Resolution::Reassign(60),
            ..Default::default()
        };
        let (out, report) = convert(&smf, &from, &to, None, &opts).unwrap();
        let parsed = parse_out(&out);
        let drums: Vec<_> = parsed.tracks[1]
            .iter()
            .filter_map(|e| match e.kind {
                TrackEventKind::Midi { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        assert_eq!(drums.len(), 5);
        assert!(matches!(drums[0], MidiMessage::NoteOn { key, .. } if key.as_int() == 30));
        assert!(matches!(drums[1], MidiMessage::NoteOff { key, .. } if key.as_int() == 30));
        assert!(matches!(drums[2], MidiMessage::NoteOn { key, .. } if key.as_int() == 60));
        assert!(matches!(drums[3], MidiMessage::NoteOff { key, .. } if key.as_int() == 60));
        let cowbell = report.rows.iter().find(|r| r.source_note == 56).unwrap();
        assert_eq!(cowbell.target_note, Some(60));
    }

    #[test]
    fn per_note_override_takes_precedence_over_a_lossy_mapping() {
        let from = map("src", &[("Open HH 4", 46, "hihat.open.4")]);
        let to = map(
            "dst",
            &[("Open HH", 46, "hihat.open"), ("Tom", 60, "tom.mid")],
        );
        // The tag resolves only through the parent-walk, so the row is LOSSY.
        let mut opts = ConvertOptions::default();
        opts.per_note.insert(46, Resolution::Reassign(60));
        let (out, report) = convert(&kick_and_hat_smf(), &from, &to, None, &opts).unwrap();
        let parsed = parse_out(&out);
        let drums: Vec<_> = parsed.tracks[0]
            .iter()
            .filter_map(|e| match e.kind {
                TrackEventKind::Midi { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        // Order: kick (kept as-is, unmapped in src), then the overridden hat.
        assert!(matches!(drums[2], MidiMessage::NoteOn { key, .. } if key.as_int() == 60));
        let row = report.rows.iter().find(|r| r.source_note == 46).unwrap();
        assert!(row.lossy);
        assert!(!row.unmapped);
        assert_eq!(row.target_note, Some(60));
        assert_eq!(row.target_name.as_deref(), Some("Tom"));
        // Dropping a lossy note removes it from the output.
        let mut opts = ConvertOptions::default();
        opts.per_note.insert(46, Resolution::Drop);
        let (out, report) = convert(&kick_and_hat_smf(), &from, &to, None, &opts).unwrap();
        let parsed = parse_out(&out);
        let drums: Vec<_> = parsed.tracks[0]
            .iter()
            .filter_map(|e| match e.kind {
                TrackEventKind::Midi { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        // Only the unmapped kick's on/off (36, kept as-is) remain.
        assert_eq!(drums.len(), 2);
        assert!(drums.iter().all(
            |m| matches!(m, MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } if key.as_int() == 36)
        ));
        let row = report.rows.iter().find(|r| r.source_note == 46).unwrap();
        assert_eq!(row.target_note, None);
        assert!(row.lossy);
    }

    #[test]
    fn invalid_smf_is_rejected() {
        let (from, to) = source_target_maps();
        assert!(convert(&[0u8; 4], &from, &to, None, &ConvertOptions::default()).is_err());
    }

    /// One-track SMF with a single kick hit (36) on the drum channel.
    fn kick_smf() -> Vec<u8> {
        let header =
            midly::Header::new(midly::Format::SingleTrack, Timing::Metrical(u15::new(480)));
        let track: Track = vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOn {
                        key: u7::new(36),
                        vel: u7::new(100),
                    },
                },
            },
            TrackEvent {
                delta: u28::new(240),
                kind: TrackEventKind::Midi {
                    channel: DRUM_CHANNEL,
                    message: MidiMessage::NoteOff {
                        key: u7::new(36),
                        vel: u7::new(64),
                    },
                },
            },
        ];
        let mut bytes = Vec::new();
        Smf {
            header,
            tracks: vec![track],
        }
        .write(&mut bytes)
        .unwrap();
        bytes
    }

    /// One-track SMF: a kick hit (36) and a hi-hat hit (46) on the drum
    /// channel.
    fn kick_and_hat_smf() -> Vec<u8> {
        let header =
            midly::Header::new(midly::Format::SingleTrack, Timing::Metrical(u15::new(480)));
        let note = |key: u8, delta: u32, on: bool| TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: DRUM_CHANNEL,
                message: if on {
                    MidiMessage::NoteOn {
                        key: u7::new(key),
                        vel: u7::new(100),
                    }
                } else {
                    MidiMessage::NoteOff {
                        key: u7::new(key),
                        vel: u7::new(64),
                    }
                },
            },
        };
        let track: Track = vec![
            note(36, 0, true),
            note(36, 240, false),
            note(46, 240, true),
            note(46, 240, false),
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
            },
        ];
        let mut bytes = Vec::new();
        Smf {
            header,
            tracks: vec![track],
        }
        .write(&mut bytes)
        .unwrap();
        bytes
    }

    #[test]
    fn used_drum_notes_scans_drum_tracks_only() {
        let smf = build_smf();
        // 36 and 56 from the drum track; the velocity-0 note-on on 38 is a
        // note-off, and the melody track's 60 must not appear.
        assert_eq!(used_drum_notes(&smf).unwrap(), vec![36, 56]);
        assert!(used_drum_notes(&[0u8; 4]).is_err());
    }

    #[test]
    fn convert_by_id_resolves_catalog_maps() {
        let smf = kick_smf();
        let (out, report) =
            convert_by_id(&smf, "gm", "ggd-invasion", &ConvertOptions::default()).unwrap();
        let parsed = parse_out(&out);
        let drums: Vec<_> = parsed.tracks[0]
            .iter()
            .filter_map(|e| match e.kind {
                TrackEventKind::Midi { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        // kick.1: GM 36 -> Invasion 24 (low register).
        assert!(matches!(drums[0], MidiMessage::NoteOn { key, .. } if key.as_int() == 24));
        let kick = report.rows.iter().find(|r| r.source_note == 36).unwrap();
        assert_eq!(kick.target_note, Some(24));
        assert_eq!(kick.target_name.as_deref(), Some("Kick"));
        assert!(!kick.unmapped);
    }

    #[test]
    fn convert_by_id_names_unknown_map() {
        let err =
            convert_by_id(&[0u8; 4], "gm", "no-such-map", &ConvertOptions::default()).unwrap_err();
        assert!(
            err.to_string().contains("unknown map id \"no-such-map\""),
            "{err}"
        );
    }

    fn event(delta: u32, channel: u4, message: MidiMessage) -> TrackEvent<'static> {
        TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi { channel, message },
        }
    }

    fn on(delta: u32, key: u8) -> TrackEvent<'static> {
        let message = MidiMessage::NoteOn {
            key: u7::new(key),
            vel: u7::new(100),
        };
        event(delta, DRUM_CHANNEL, message)
    }

    fn off(delta: u32, key: u8) -> TrackEvent<'static> {
        let message = MidiMessage::NoteOff {
            key: u7::new(key),
            vel: u7::new(64),
        };
        event(delta, DRUM_CHANNEL, message)
    }

    /// Polyphonic aftertouch: the choke of an e-kit cymbal.
    fn choke(delta: u32, key: u8) -> TrackEvent<'static> {
        let message = MidiMessage::Aftertouch {
            key: u7::new(key),
            vel: u7::new(127),
        };
        event(delta, DRUM_CHANNEL, message)
    }

    fn end(delta: u32) -> TrackEvent<'static> {
        TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Meta(midly::MetaMessage::EndOfTrack),
        }
    }

    fn write_smf(tracks: Vec<Track<'static>>) -> Vec<u8> {
        let header = midly::Header::new(midly::Format::Parallel, Timing::Metrical(u15::new(480)));
        let mut bytes = Vec::new();
        Smf { header, tracks }.write(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn chokes_are_moved_kept_reassigned_and_dropped_with_their_note() {
        let from = map(
            "src",
            &[
                ("Crash", 49, "crash.1"),
                ("Splash", 55, "splash.1"),
                ("Ride", 51, "ride.bow"),
                ("China", 52, "china.1"),
            ],
        );
        let to = map(
            "dst",
            &[
                ("Crash", 30, "crash.1"),
                ("Splash", 31, "splash.1"),
                ("Ride", 32, "ride.bow"),
                ("China", 33, "china.1"),
            ],
        );
        // 49, 55, 51, 52 are mapped (the last three overridden by note); 60,
        // 61, 62 are not in the source map.
        let mut opts = ConvertOptions::default();
        opts.per_note.insert(55, Resolution::Reassign(70));
        opts.per_note.insert(51, Resolution::Keep);
        opts.per_note.insert(52, Resolution::Drop);
        opts.per_note.insert(61, Resolution::Drop);
        opts.per_note.insert(62, Resolution::Reassign(71));
        let hit = |key| [on(10, key), choke(20, key), off(30, key)];
        let input = [49, 55, 51, 52, 60, 61, 62]
            .into_iter()
            .flat_map(hit)
            .chain([end(0)])
            .collect();

        let (out, report) = convert(&write_smf(vec![input]), &from, &to, None, &opts).unwrap();

        // A dropped hit (52, 61) hands its 60 ticks to the next event.
        let expected: Track = vec![
            on(10, 30),
            choke(20, 30),
            off(30, 30),
            on(10, 70),
            choke(20, 70),
            off(30, 70),
            on(10, 51),
            choke(20, 51),
            off(30, 51),
            on(70, 60),
            choke(20, 60),
            off(30, 60),
            on(70, 71),
            choke(20, 71),
            off(30, 71),
            end(0),
        ];
        assert_eq!(parse_out(&out).tracks[0], expected);
        assert!(report.rows.iter().all(|r| r.hit_count == 1));
    }

    #[test]
    fn a_dropped_trailing_choke_keeps_the_track_length() {
        let (from, to) = source_target_maps();
        let input = write_smf(vec![vec![on(0, 36), choke(240, 56)]]);
        let opts = ConvertOptions {
            resolution: Resolution::Drop,
            ..Default::default()
        };
        let (out, report) = convert(&input, &from, &to, None, &opts).unwrap();
        assert_eq!(parse_out(&out).tracks[0], vec![on(0, 30), end(240)]);
        // A choke is not a hit and makes no report row.
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].source_note, 36);
        assert_eq!(report.rows[0].hit_count, 1);
    }

    #[test]
    fn aftertouch_outside_the_drum_notes_is_untouched() {
        let (from, to) = source_target_maps();
        let melody = u4::new(0);
        let poly = MidiMessage::Aftertouch {
            key: u7::new(36),
            vel: u7::new(127),
        };
        let channel_wide = MidiMessage::ChannelAftertouch { vel: u7::new(127) };
        let note = MidiMessage::NoteOn {
            key: u7::new(36),
            vel: u7::new(100),
        };
        // A melody track, and a track with aftertouch but no notes.
        let melody_track: Track = vec![event(0, melody, note), event(10, melody, poly), end(0)];
        let no_notes: Track = vec![choke(0, 36), end(0)];
        // On the drum track: another channel's aftertouch, and channel
        // aftertouch, which names no note.
        let drums: Track = vec![
            on(0, 36),
            event(10, melody, poly),
            event(10, DRUM_CHANNEL, channel_wide),
            end(0),
        ];
        let input = write_smf(vec![melody_track.clone(), no_notes.clone(), drums]);

        let (out, _) = convert(&input, &from, &to, None, &ConvertOptions::default()).unwrap();

        let parsed = parse_out(&out);
        assert_eq!(parsed.tracks[0], melody_track);
        assert_eq!(parsed.tracks[1], no_notes);
        assert_eq!(
            parsed.tracks[2],
            vec![
                on(0, 30),
                event(10, melody, poly),
                event(10, DRUM_CHANNEL, channel_wide),
                end(0),
            ]
        );
    }

    #[test]
    fn notes_merged_onto_one_target_keep_every_event_in_order() {
        let from = map(
            "src",
            &[("Crash", 49, "crash.1"), ("Splash", 55, "splash.1")],
        );
        let to = map("dst", &[("Crash", 30, "crash.1")]);
        // Both hit on the same tick with the offs apart, then overlapping.
        let input = write_smf(vec![vec![
            on(0, 49),
            on(0, 55),
            choke(100, 49),
            off(20, 49),
            off(120, 55),
            on(240, 49),
            on(120, 55),
            off(120, 49),
            off(120, 55),
            end(0),
        ]]);

        let (out, report) = convert(&input, &from, &to, None, &ConvertOptions::default()).unwrap();

        assert_eq!(
            parse_out(&out).tracks[0],
            vec![
                on(0, 30),
                on(0, 30),
                choke(100, 30),
                off(20, 30),
                off(120, 30),
                on(240, 30),
                on(120, 30),
                off(120, 30),
                off(120, 30),
                end(0),
            ]
        );
        // Both sources keep their own row and hit count.
        let rows: Vec<_> = report
            .rows
            .iter()
            .map(|r| (r.source_note, r.hit_count, r.target_note))
            .collect();
        assert_eq!(rows, vec![(49, 2, Some(30)), (55, 2, Some(30))]);
    }
}
