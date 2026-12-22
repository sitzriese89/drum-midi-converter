//! What the data of a built-in map must satisfy, so that a mistake in
//! `data/maps/` fails the tests: the rules of user maps (the same code,
//! [`DrumMap::builtin_issues`]), plus two that only built-ins are held to.
//!
//! - A fallback rule starts from a tag the map has.
//! - Every tag is in the tag list of `docs/tag-taxonomy.md`.

use crate::catalog::EMBEDDED_MAPS;
use crate::map::DrumMap;
use crate::tags::{ArticulationTag, KNOWN_FAMILIES};

const TAXONOMY: &str = include_str!("../../../docs/tag-taxonomy.md");

/// The patterns in the ```` ```tags ```` block of the taxonomy doc.
fn tag_list() -> Vec<&'static str> {
    let list: Vec<&str> = TAXONOMY
        .lines()
        .skip_while(|line| *line != "```tags")
        .skip(1)
        .take_while(|line| *line != "```")
        .flat_map(str::split_whitespace)
        .collect();
    assert!(!list.is_empty(), "no tag list in docs/tag-taxonomy.md");
    list
}

/// A number from `min` up, written without leading zeros.
fn is_number(segment: &str, min: u8) -> bool {
    segment
        .parse::<u8>()
        .is_ok_and(|n| n >= min && n.to_string() == segment)
}

fn matches(pattern: &str, segments: &[&str]) -> bool {
    pattern.split('.').count() == segments.len()
        && pattern
            .split('.')
            .zip(segments)
            .all(|(p, s)| p == *s || (p == "N" && is_number(s, 1)))
}

/// Listed as written, or as a numbered duplicate of a listed tag.
fn in_taxonomy(tag: &ArticulationTag) -> bool {
    let text = tag.to_string();
    let segments: Vec<&str> = text.split('.').collect();
    let (last, head) = segments.split_last().expect("a tag has a segment");
    tag_list()
        .iter()
        .any(|p| matches(p, &segments) || (is_number(last, 2) && matches(p, head)))
}

/// Everything wrong with the text of a built-in map.
fn problems(text: &str) -> Vec<String> {
    let map = match DrumMap::from_toml(text) {
        Ok(map) => map,
        Err(error) => return vec![error.to_string()],
    };
    let mut problems: Vec<String> = map
        .builtin_issues()
        .into_iter()
        .map(|issue| format!("{}: {}", issue.field, issue.message))
        .collect();

    let rules = map.fallback.iter().flat_map(|section| &section.rules);
    for rule in rules.clone() {
        if map.note_for_tag(&rule.from).is_none() {
            problems.push(format!(
                "fallback rule starts from {}, which no note of the map has",
                rule.from
            ));
        }
    }
    let note_tags = map.notes.values().map(|entry| &entry.tag);
    for tag in note_tags.chain(rules.flat_map(|rule| [&rule.from, &rule.to])) {
        if !in_taxonomy(tag) {
            problems.push(format!(
                "tag {tag} is not in the tag list of docs/tag-taxonomy.md"
            ));
        }
    }
    problems
}

#[test]
fn every_built_in_map_passes() {
    let wrong: Vec<String> = EMBEDDED_MAPS
        .iter()
        .flat_map(|(file, text)| {
            problems(text)
                .into_iter()
                .map(move |p| format!("{file}: {p}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each mistake the checks are for is found.
#[test]
fn a_mistake_in_a_built_in_map_is_reported() {
    let good = r#"
        id = "new-kit"
        name = "New Kit"
        vendor = "Vendor"

        [notes.36]
        name = "Kick"
        tag = "kick.1"

        [notes.46]
        name = "Open Hat"
        tag = "hihat.open.2"

        [fallback]
        [[fallback.rules]]
        from = "hihat.open.2"
        to = "hihat.open"
    "#;
    assert_eq!(problems(good), Vec::<String>::new());
    for (old, new, expected) in [
        ("vendor =", "vendr =", "unknown field `vendr`"),
        (
            "tag = \"kick.1\"",
            "tga = \"kick.1\"",
            "unknown field `tga`",
        ),
        ("\"kick.1\"", "\"gong.1\"", "unknown tag family \"gong\""),
        ("\"kick.1\"", "\"kick.lft\"", "tag kick.lft is not in"),
        (
            "to = \"hihat.open\"",
            "to = \"hihat.opne\"",
            "tag hihat.opne is not in",
        ),
        (
            "from = \"hihat.open.2\"",
            "from = \"hihat.open.3\"",
            "starts from hihat.open.3, which no note",
        ),
        ("\"Kick\"", "\" \"", "notes.36.name"),
        ("\"New Kit\"", "\"\"", "name: the display name"),
        ("\"Vendor\"", "\"\"", "vendor: the vendor"),
        ("\"new-kit\"", "\"New Kit\"", "id: the id must be"),
        (
            "to = \"hihat.open\"",
            "to = \"hihat.open.2\"",
            "LESS specific",
        ),
    ] {
        let found = problems(&good.replacen(old, new, 1));
        assert!(
            found.iter().any(|p| p.contains(expected)),
            "{new}: {found:?}"
        );
    }
}

/// The tag list and `KNOWN_FAMILIES` (what user maps are held to) name the
/// same instrument families.
#[test]
fn the_tag_list_and_known_families_agree() {
    let mut listed: Vec<&str> = tag_list()
        .iter()
        .map(|pattern| pattern.split('.').next().unwrap())
        .collect();
    listed.sort_unstable();
    listed.dedup();
    let mut known = KNOWN_FAMILIES.to_vec();
    known.sort_unstable();
    assert_eq!(listed, known);
}

#[test]
fn numbered_tags_and_duplicates_are_in_the_taxonomy() {
    let tag = |text| ArticulationTag::parse(text).unwrap();
    for text in ["crash.7", "hihat.aux.2.open.3", "crash.4.bow.tip.2"] {
        assert!(in_taxonomy(&tag(text)), "{text}");
    }
    for text in ["crash", "crash.0", "crash.01", "snare.center.1", "kick.1.x"] {
        assert!(!in_taxonomy(&tag(text)), "{text}");
    }
}
