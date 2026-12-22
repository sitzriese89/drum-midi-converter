//! Tag-matching conversion engine (ADR-001, ADR-004, ADR-005).
//!
//! # Mapping resolution order (per source note)
//!
//! The source note's tag is looked up in the target map. If it isn't there,
//! the converter searches outwards from it, fewest steps first (ADR-008).
//! At every tag it reaches it checks the target map, then the per-pair
//! override (see [`crate::overrides`]). The steps from a tag, in order:
//!
//! 1. The source map's own fallback rules.
//! 2. The shared fallback table (see [`crate::fallback`]), same instrument.
//! 3. The tag without its last segment.
//! 4. Shared rules that carry the last segments over to a sibling
//!    (`china.2.mute` -> `china.1.mute`).
//!
//! Only when no tag reached this way matches does the search go on to
//! another instrument, and last to the bare family name. A tag is never
//! visited twice, so rules may form cycles.
//!
//! Every match other than the source tag itself is LOSSY (ADR-005),
//! per-pair overrides included.
//!
//! Unmapped notes pass through unchanged by default ([`Resolution::Keep`],
//! ADR-004) and are recorded in the report.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::fallback::{FallbackTable, tag_number};
use crate::map::DrumMap;
use crate::overrides::OverrideTable;

use crate::tags::ArticulationTag;

/// What to do with an unmapped note (ADR-004, SPEC §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Resolution {
    /// Keep the note number unchanged (default).
    #[default]
    Keep,
    /// Drop the note from the output.
    Drop,
    /// Reassign to a fixed target note number.
    Reassign(u8),
}

/// Conversion options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvertOptions {
    /// Default resolution for unmapped notes.
    #[serde(default)]
    pub resolution: Resolution,
    /// Per-note resolution overrides, keyed by source note number; takes
    /// precedence over `resolution` for that note.
    #[serde(default)]
    pub per_note: HashMap<u8, Resolution>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions {
            resolution: Resolution::Keep,
            per_note: HashMap::new(),
        }
    }
}

impl ConvertOptions {
    /// Explicit per-note resolution, `Some` only when the user set an
    /// override for exactly this note (unmapped AND lossy rows, SPEC §4.3).
    /// Unlike [`Self::resolution_for`] this never falls back to the default,
    /// so it can safely take precedence over the tag mapping.
    pub fn explicit_resolution(&self, note: u8) -> Option<Resolution> {
        self.per_note.get(&note).copied()
    }

    /// Effective resolution for one source note.
    pub fn resolution_for(&self, note: u8) -> Resolution {
        self.per_note.get(&note).copied().unwrap_or(self.resolution)
    }
}

/// How a source note number was resolved into a target note number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedNote {
    /// Target MIDI note number.
    pub target: u8,
    /// Target note display name.
    pub target_name: String,
    /// `true` when the match is not the source tag itself — reported as
    /// LOSSY.
    pub lossy: bool,
}

/// Build the note-number -> note-number mapping for a map pair, in the
/// resolution order of the module docs. Notes whose tag never resolves have
/// no entry.
pub fn build_mapping(
    from: &DrumMap,
    to: &DrumMap,
    overrides: Option<&OverrideTable>,
) -> HashMap<u8, MappedNote> {
    build_mapping_with(from, to, overrides, FallbackTable::shared())
}

fn build_mapping_with(
    from: &DrumMap,
    to: &DrumMap,
    overrides: Option<&OverrideTable>,
    shared: &FallbackTable,
) -> HashMap<u8, MappedNote> {
    let search = Search {
        from,
        to,
        overrides,
        shared,
        max_number: to
            .notes
            .values()
            .flat_map(|entry| entry.tag.segments())
            .filter_map(|segment| tag_number(segment))
            .max()
            .unwrap_or(0),
    };
    from.notes
        .iter()
        .filter_map(|(&note, entry)| Some((note, search.resolve(&entry.tag)?)))
        .collect()
}

/// The search for one map pair.
struct Search<'a> {
    from: &'a DrumMap,
    to: &'a DrumMap,
    overrides: Option<&'a OverrideTable>,
    shared: &'a FallbackTable,
    /// Highest number in the target's tags; counting up past it is useless.
    max_number: i64,
}

impl Search<'_> {
    /// Find the target note for a source tag, `None` when it is unmapped.
    fn resolve(&self, tag: &ArticulationTag) -> Option<MappedNote> {
        let mut seen: HashSet<ArticulationTag> = HashSet::new();
        let mut queue = VecDeque::from([tag.clone()]);
        // Steps held back until the queue runs dry: other instruments, then
        // bare family names.
        let mut other: Vec<ArticulationTag> = Vec::new();
        let mut bare: Vec<ArticulationTag> = Vec::new();
        loop {
            while let Some(current) = queue.pop_front() {
                if seen.contains(&current) {
                    continue;
                }
                if let Some(target) = self.target_note(&current) {
                    return Some(self.mapped_note(target, tag));
                }
                if let Some(fallback) = &self.from.fallback {
                    let rules = fallback.rules.iter().filter(|r| r.from == current);
                    queue.extend(rules.map(|r| r.to.clone()));
                }
                let shared = self.shared.substitutes(&current, self.max_number);
                queue.extend(shared.exact);
                match current.parent() {
                    Some(parent) if parent.qualifiers() == 1 => bare.push(parent),
                    Some(parent) => queue.push_back(parent),
                    None => {}
                }
                queue.extend(shared.carried);
                other.extend(shared.otherwise);
                seen.insert(current);
            }
            let next = if other.is_empty() {
                &mut bare
            } else {
                &mut other
            };
            if next.is_empty() {
                return None;
            }
            queue.extend(next.drain(..));
        }
    }

    /// The target note for one tag: the tag itself, else its override.
    fn target_note(&self, tag: &ArticulationTag) -> Option<u8> {
        self.to.note_for_tag(tag).or_else(|| {
            let overridden = self.overrides?.get(tag)?;
            self.to.note_for_tag(overridden)
        })
    }

    fn mapped_note(&self, target: u8, source: &ArticulationTag) -> MappedNote {
        let entry = &self.to.notes[&target];
        MappedNote {
            target,
            target_name: entry.name.clone(),
            lossy: &entry.tag != source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::{map, t};

    #[test]
    fn exact_tag_match_wins() {
        let from = map("a", &[("Snare", 38, "snare.center")]);
        let to = map("b", &[("Center Snare", 40, "snare.center")]);
        let m = build_mapping(&from, &to, None);
        assert_eq!(m[&38].target, 40);
        assert!(!m[&38].lossy);
    }

    #[test]
    fn override_beats_parent_walk() {
        let from = map("a", &[("Rimshot", 38, "snare.rimshot")]);
        let to = map(
            "b",
            &[
                ("Snare", 37, "snare"),
                ("Side Stick", 40, "snare.sidestick"),
            ],
        );
        let ovl = OverrideTable::parse_for(
            r#"
            from = "a"
            to = "b"
            [[rules]]
            from = "snare.rimshot"
            to = "snare.sidestick"
        "#,
            "a",
            "b",
        )
        .unwrap();
        let m = build_mapping(&from, &to, Some(&ovl));
        // Without override the parent walk would land on bare `snare` (37).
        assert_eq!(m[&38].target, 40);
        // An override picks a different articulation, so it is LOSSY (ADR-008).
        assert!(m[&38].lossy);
    }

    #[test]
    fn parent_walk_fires_and_is_lossy() {
        let from = map("a", &[("Open HH 4", 46, "hihat.open.4")]);
        let to = map(
            "b",
            &[
                ("Open HH", 46, "hihat.open"),
                ("Closed HH", 42, "hihat.closed"),
            ],
        );
        let m = build_mapping(&from, &to, None);
        assert_eq!(m[&46].target, 46);
        assert!(m[&46].lossy);
    }

    #[test]
    fn parent_walk_walks_to_family() {
        let from = map("a", &[("Rimshot", 38, "snare.rimshot")]);
        let to = map("b", &[("Snare", 40, "snare")]);
        let m = build_mapping(&from, &to, None);
        assert_eq!(m[&38].target, 40);
        assert!(m[&38].lossy);
    }

    #[test]
    fn documented_rule_fires_before_parent_walk() {
        let mut from = map("a", &[("Open HH 4", 46, "hihat.open.4")]);
        from.fallback = Some(crate::map::FallbackSection {
            rules: vec![crate::map::FallbackRule {
                from: t("hihat.open.4"),
                to: t("hihat.closed"),
            }],
        });
        let to = map(
            "b",
            &[
                ("Open HH", 46, "hihat.open"),
                ("Closed HH", 42, "hihat.closed"),
            ],
        );
        let m = build_mapping(&from, &to, None);
        assert_eq!(m[&46].target, 42);
        assert!(m[&46].lossy);
    }

    #[test]
    fn unresolved_notes_are_unmapped() {
        let from = map("a", &[("Cowbell", 56, "misc.cowbell")]);
        let to = map("b", &[("Snare", 40, "snare")]);
        let m = build_mapping(&from, &to, None);
        assert!(!m.contains_key(&56));
    }

    /// Target tag and LOSSY flag for a single source tag.
    fn resolve(source: &str, target: &[&str], table: &FallbackTable) -> Option<(String, bool)> {
        resolve_with_rules(source, target, &[], table)
    }

    fn resolve_with_rules(
        source: &str,
        target: &[&str],
        map_rules: &[(&str, &str)],
        table: &FallbackTable,
    ) -> Option<(String, bool)> {
        let mut from = map("a", &[("Source", 1, source)]);
        from.fallback = Some(crate::map::FallbackSection {
            rules: map_rules
                .iter()
                .map(|(from, to)| crate::map::FallbackRule {
                    from: t(from),
                    to: t(to),
                })
                .collect(),
        });
        let entries: Vec<(&str, u8, &str)> =
            (1u8..).zip(target).map(|(n, tag)| ("T", n, *tag)).collect();
        let to = map("b", &entries);
        let mapping = build_mapping_with(&from, &to, None, table);
        let hit = mapping.get(&1)?;
        Some((to.notes[&hit.target].tag.to_string(), hit.lossy))
    }

    fn shared(source: &str, target: &[&str]) -> Option<String> {
        resolve(source, target, FallbackTable::shared()).map(|(tag, _)| tag)
    }

    #[test]
    fn fallbacks_chain_and_are_lossy() {
        assert_eq!(
            resolve("tom.rack.3", &["tom.rack.1"], FallbackTable::shared()),
            Some(("tom.rack.1".into(), true))
        );
        // The nearest drum wins, whichever way the numbers go.
        for (source, target, expected) in [
            ("tom.rack.3", ["tom.rack.1", "tom.rack.2"], "tom.rack.2"),
            ("tom.rack.3", ["tom.rack.1", "tom.rack.4"], "tom.rack.4"),
            ("tom.floor.6", ["tom.rack.1", "tom.floor.2"], "tom.floor.2"),
            (
                "hihat.open.1",
                ["hihat.open.2", "hihat.open.4"],
                "hihat.open.2",
            ),
            (
                "hihat.open.5.tip",
                ["hihat.closed", "hihat.open.3"],
                "hihat.open.3",
            ),
            // Two crashes that alternate still do on a kit with two crashes.
            ("crash.3", ["crash.1", "crash.2"], "crash.1"),
            ("crash.4", ["crash.1", "crash.2"], "crash.2"),
        ] {
            assert_eq!(
                shared(source, &target).as_deref(),
                Some(expected),
                "{source}"
            );
        }
    }

    #[test]
    fn same_instrument_comes_before_another_one() {
        for (source, target, expected) in [
            ("china.2", ["crash.2", "china.1"], "china.1"),
            ("splash.2.mute", ["crash.2.mute", "splash.1"], "splash.1"),
            ("china.1", ["crash.1", "crash.chinese"], "crash.chinese"),
            ("stack.1", ["crash.1", "china.1"], "china.1"),
            ("tom.floor.2", ["tom.rack.1", "tom.floor.1"], "tom.floor.1"),
            // Another instrument is still better than nothing, and keeps the
            // articulation where the target has it.
            ("china.2.mute", ["crash.2", "crash.2.mute"], "crash.2.mute"),
            ("bell.2", ["crash.1", "ride.bell"], "ride.bell"),
        ] {
            assert_eq!(
                shared(source, &target).as_deref(),
                Some(expected),
                "{source}"
            );
        }
        // No drum stands in for one of the core instruments.
        assert_eq!(shared("ride.1", &["crash.1", "hihat.closed"]), None);
    }

    #[test]
    fn a_muted_hit_stays_on_its_cymbal_else_stays_muted() {
        assert_eq!(
            shared("crash.3.mute", &["crash.3", "crash.1.mute"]).as_deref(),
            Some("crash.3")
        );
        assert_eq!(
            shared("crash.3.mute", &["crash.1", "crash.1.mute"]).as_deref(),
            Some("crash.1.mute")
        );
    }

    #[test]
    fn map_rules_win_over_the_shared_table_and_chain_with_it() {
        let table = FallbackTable::shared();
        let target = ["crash.1", "china.1", "splash.1"];
        assert_eq!(shared("china.2", &target).as_deref(), Some("china.1"));
        let hit = resolve_with_rules("china.2", &target, &[("china.2", "splash.1")], table);
        assert_eq!(hit, Some(("splash.1".into(), true)));
        // The rule's own target is missing: the shared table goes on from it.
        let hit = resolve_with_rules("clap.1", &target, &[("clap.1", "splash.3")], table);
        assert_eq!(hit, Some(("splash.1".into(), true)));
    }

    #[test]
    fn cycles_end() {
        let table = FallbackTable::parse(
            r#"
            [[rules]]
            from = "kick.1"
            to = ["kick.2"]
            [[rules]]
            from = "kick.2"
            to = ["kick.1", "kick.3"]
            [[rules]]
            from = "kick.3"
            to = ["kick.2"]
            otherwise = ["snare.1"]
            [[rules]]
            from = "snare.1"
            to = ["snare.2"]
            otherwise = ["kick.1"]
        "#,
        )
        .unwrap();
        assert_eq!(resolve("kick.1", &["clap.1"], &table), None);
        // A match behind the cycle is still found.
        let hit = resolve("kick.1", &["clap.1", "snare.2"], &table);
        assert_eq!(hit, Some(("snare.2".into(), true)));
        // The same for cycles in a map's own rules.
        let rules = [("clap.1", "shaker.1"), ("shaker.1", "clap.1")];
        assert_eq!(
            resolve_with_rules("clap.1", &["kick.1"], &rules, &table),
            None
        );
    }

    #[test]
    fn resolution_for_respects_per_note() {
        let mut opts = ConvertOptions::default();
        assert_eq!(opts.resolution_for(56), Resolution::Keep);
        opts.resolution = Resolution::Drop;
        opts.per_note.insert(56, Resolution::Reassign(60));
        assert_eq!(opts.resolution_for(56), Resolution::Reassign(60));
        assert_eq!(opts.resolution_for(38), Resolution::Drop);
    }
}
