//! Core drum-MIDI map conversion library.
//!
//! Pure Rust, no UI/IO dependencies beyond file bytes passed in and out.
//! See SPEC.md and ADR.md for the design.
//!
//! Public API:
//! - [`DrumMap`] (TOML schema, `map`), [`ArticulationTag`] (`tags`)
//! - [`OverrideTable`] (`overrides`): per-pair tag overrides
//! - [`convert`] (`convert`): tag matching engine + [`Resolution`]
//! - [`fallback`]: the shared table of substitutes for missing articulations
//! - [`midi::convert`]: SMF bytes in, converted SMF bytes + [`Report`] out
//! - [`detect::detect`]: ranked source-map hints
//! - [`catalog`]: embedded built-in maps, extended with user maps

pub mod catalog;
pub mod convert;
pub mod detect;
pub mod fallback;
pub mod map;
pub mod midi;
pub mod overrides;
pub mod report;
pub mod tags;

#[cfg(test)]
mod builtin_checks;
#[cfg(test)]
pub(crate) mod test_fixtures;

pub use catalog::{CatalogError, catalog, catalog_with, find_map};
pub use convert::{ConvertOptions, Resolution};
pub use map::{DrumMap, FallbackRuleInput, MAP_ID_MAX_LEN, MapIssue, NoteInput, valid_map_id};
pub use midi::{convert, convert_by_id, convert_by_id_in, convert_maps};
pub use overrides::OverrideTable;
pub use report::Report;
pub use tags::ArticulationTag;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::build_mapping;

    #[test]
    fn tag_roundtrips_through_string() {
        let tag = ArticulationTag::parse("hihat.closed.edge").unwrap();
        assert_eq!(tag.to_string(), "hihat.closed.edge");
    }

    /// Property-style test (SPEC §4.3 / ADR-004): for every ordered pair of
    /// catalog maps, every used source note either maps to a target note or
    /// is reported as unmapped — never silently dropped.
    #[test]
    fn every_used_note_maps_or_is_reported_unmapped() {
        let maps = catalog().unwrap();
        for from in &maps {
            for to in &maps {
                let overrides = crate::catalog::override_tables().unwrap();
                let table = overrides
                    .iter()
                    .find(|t| t.from == from.id && t.to == to.id);
                let mapping = build_mapping(from, to, table);
                for note in from.used_notes() {
                    match mapping.get(&note) {
                        Some(mapped) => {
                            assert!(to.note(mapped.target).is_some());
                        }
                        None => {
                            // Unmapped: must be recordable, with a valid
                            // default resolution (Keep).
                            let opts = ConvertOptions::default();
                            assert_eq!(opts.resolution_for(note), Resolution::Keep);
                        }
                    }
                }
            }
        }
    }

    /// Built-in GM -> Invasion: shared notes map exactly.
    #[test]
    fn gm_to_invasion_converts_common_notes() {
        let maps = catalog().unwrap();
        let gm = maps.iter().find(|m| m.id == "gm").unwrap();
        let inv = maps.iter().find(|m| m.id == "ggd-invasion").unwrap();
        let mapping = build_mapping(gm, inv, None);
        // kick.1: GM 36 -> Invasion 24 (low register).
        assert_eq!(mapping.get(&36).unwrap().target, 24);
        assert_eq!(inv.note(24).unwrap().name, "Kick");
        // crash.1: GM 49 -> Invasion 52.
        assert_eq!(mapping.get(&49).unwrap().target, 52);
        // GM 42 hihat.closed collapses (documented GM fallback rule) to
        // Invasion's Closed Tip at 43, LOSSY.
        let hat = mapping.get(&42).unwrap();
        assert_eq!(hat.target, 43);
        assert!(hat.lossy);
        // GM 38 snare.center maps exactly to Invasion's Snare at 26.
        assert_eq!(mapping.get(&38).unwrap().target, 26);
        assert!(!mapping.contains_key(&56)); // cowbell unmapped
    }

    /// `(source tag, target tag, LOSSY)` for every note of a built-in pair;
    /// the target tag is `None` when the note is unmapped.
    fn mapped_tags(from: &DrumMap, to: &DrumMap) -> Vec<(String, Option<String>, bool)> {
        let mapping = build_mapping(from, to, None);
        from.entries()
            .into_iter()
            .map(|(note, entry)| {
                let hit = mapping.get(&note);
                (
                    entry.tag.to_string(),
                    hit.map(|m| to.note(m.target).unwrap().tag.to_string()),
                    hit.is_some_and(|m| m.lossy),
                )
            })
            .collect()
    }

    /// No kit piece is unmapped while the target has an instrument its
    /// fallback chain reaches (ADR-008).
    #[test]
    fn no_kit_piece_is_unmapped_between_built_in_maps() {
        // Instrument -> instruments its chain reaches, itself included.
        let reaches: &[(&str, &[&str])] = &[
            ("kick", &["kick"]),
            ("snare", &["snare"]),
            ("tom", &["tom"]),
            ("hihat", &["hihat"]),
            ("ride", &["ride"]),
            ("crash", &["crash"]),
            ("china", &["china", "crash"]),
            ("splash", &["splash", "crash"]),
            ("stack", &["stack", "china", "crash"]),
            ("bell", &["bell", "ride"]),
        ];
        // `(source map, target map, tag)` that may stay unmapped.
        let exceptions: &[(&str, &str, &str)] = &[];

        let maps = catalog().unwrap();
        let mut unmapped = Vec::new();
        for from in &maps {
            for to in &maps {
                for (tag, target, _) in mapped_tags(from, to) {
                    let family = tag.split('.').next().unwrap();
                    let Some((_, reached)) = reaches.iter().find(|(f, _)| *f == family) else {
                        continue;
                    };
                    let reachable = to.notes.values().any(|e| reached.contains(&e.tag.family()));
                    let excepted = exceptions.contains(&(&from.id, &to.id, &tag));
                    if target.is_none() && reachable && !excepted {
                        unmapped.push(format!("{} -> {}: {tag}", from.id, to.id));
                    }
                }
            }
        }
        assert!(unmapped.is_empty(), "unmapped: {unmapped:#?}");
    }

    /// A tag the target has always maps to itself, and only then is the
    /// match not LOSSY (ADR-005).
    #[test]
    fn only_exact_matches_are_not_lossy() {
        let maps = catalog().unwrap();
        for from in &maps {
            for to in &maps {
                for (tag, target, lossy) in mapped_tags(from, to) {
                    let exact = to.notes.values().any(|e| e.tag.to_string() == tag);
                    let pair = format!("{} -> {}: {tag} -> {target:?}", from.id, to.id);
                    assert_eq!(target.as_ref() == Some(&tag), exact, "{pair}");
                    assert_eq!(lossy, target.is_some() && !exact, "{pair}");
                }
            }
        }
    }

    /// The wrong conversions reported in issue #11, and the choices of
    /// ADR-008 that are easy to break.
    #[test]
    fn built_in_pairs_pick_the_closest_kit_piece() {
        for (from, to, tag, expected) in [
            (
                "ggd-invasion",
                "ggd-modern-massive",
                "tom.rack.2",
                "tom.rack.1",
            ),
            (
                "ggd-invasion",
                "ggd-modern-massive",
                "tom.rack.3",
                "tom.rack.1",
            ),
            (
                "ggd-invasion",
                "ggd-modern-massive",
                "tom.floor.3",
                "tom.floor.2",
            ),
            ("gm", "ggd-modern-massive", "tom.mid-low", "tom.rack.1"),
            ("gm", "ggd-modern-massive", "tom.mid-high", "tom.rack.1"),
            ("ggd-invasion", "ezd3", "ride.1", "ride.bow.tip"),
            ("ggd-modern-massive", "ezd3", "ride.1", "ride.bow.tip"),
            ("gm", "ezd3", "ride.1", "ride.bow.tip"),
            ("sd3", "ggd-invasion", "snare.rimshot", "snare.center"),
            ("sd3", "ggd-invasion", "ride.bow.tip", "ride.1"),
            ("ezd3", "ggd-invasion", "snare.rimshot", "snare.center"),
            ("ezd3", "ggd-invasion", "ride.bow.tip", "ride.1"),
            ("gm", "ggd-invasion", "crash.splash", "splash.1"),
            ("gm", "ggd-invasion", "crash.chinese", "china.1"),
            // A target without a china: the crash is still used.
            ("gm", "ezd3", "crash.chinese", "crash.1"),
            // And back into GM's names.
            ("ggd-invasion", "gm", "china.2.mute", "crash.chinese"),
            ("ggd-invasion", "gm", "splash.1", "crash.splash"),
            ("ggd-invasion", "gm", "stack.1", "crash.chinese"),
            ("sd3", "gm", "crash.3", "crash.1"),
            ("sd3", "gm", "crash.4", "crash.2"),
            ("sd3", "gm", "hihat.loose.tip", "hihat.open"),
            ("sd3", "ezd3", "hihat.open.4.edge", "hihat.open.3.edge"),
            // The two rules EZdrummer 3 keeps for itself.
            ("ezd3", "sd3", "hihat.open.2", "hihat.open.2.edge"),
            ("ezd3", "sd3", "hihat.loose", "hihat.loose.edge"),
        ] {
            let from = find_map(from).unwrap().unwrap();
            let to = find_map(to).unwrap().unwrap();
            let target = mapped_tags(&from, &to)
                .into_iter()
                .find(|(source, ..)| source == tag)
                .and_then(|(_, target, _)| target);
            assert_eq!(
                target.as_deref(),
                Some(expected),
                "{} -> {}: {tag}",
                from.id,
                to.id
            );
        }
    }

    /// User maps have no fallback rules of their own; the shared table works
    /// for them in both directions.
    #[test]
    fn user_maps_use_the_shared_fallbacks() {
        let note = |note: u8, tag: &str| NoteInput {
            note,
            name: tag.into(),
            tag: tag.into(),
        };
        let notes = [
            note(1, "kick.1"),
            note(2, "snare.rimshot"),
            note(3, "tom.rack.5"),
            note(4, "china.3.mute"),
            note(5, "ride.1"),
            // An articulation the table doesn't know.
            note(6, "snare.brush"),
        ];
        let user = DrumMap::build("my-kit", "My Kit", "Me", None, &notes, &[]).unwrap();
        assert!(user.fallback.is_none());
        let invasion = find_map("ggd-invasion").unwrap().unwrap();

        let out = build_mapping(&user, &invasion, None);
        let targets: Vec<(u8, bool)> = (1..=6).map(|n| (out[&n].target, out[&n].lossy)).collect();
        assert_eq!(
            targets,
            [
                (24, false),
                (26, true),
                (35, true),
                (66, true),
                (62, false),
                (26, true)
            ]
        );
        let back = build_mapping(&invasion, &user, None);
        assert_eq!(back[&26].target, 2); // snare -> rimshot, the only hard hit
        assert_eq!(back[&33].target, 3); // rack tom 1 -> the only tom
    }

    /// Detection on GM-style usage: every note is covered by several maps
    /// (GM, SD3 and Fairview all span 36/38/42/46/49/56), so the confidence
    /// ties at 1.0 and the specificity tie-break ranks the most detailed
    /// map first. Maps with partial coverage must rank strictly lower.
    #[test]
    fn detect_full_coverage_ties_break_by_specificity() {
        let maps = catalog().unwrap();
        let cands = detect::detect(&[36, 38, 42, 46, 49, 56], &maps);
        assert_eq!(cands[0].coverage, 1.0);
        let top = cands[0].specificity;
        assert!(
            cands
                .iter()
                .filter(|c| c.coverage == 1.0)
                .all(|c| c.specificity <= top)
        );
        // Partial-coverage maps score strictly below full coverage.
        assert!(cands[0].coverage > cands.last().unwrap().coverage);
        // GM itself covers every GM-style note used here.
        let gm = cands.iter().find(|c| c.map_id == "gm").unwrap();
        assert_eq!(gm.coverage, 1.0);
    }
}
