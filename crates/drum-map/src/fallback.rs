//! Shared fallback table (SPEC §3.3, ADR-008).
//!
//! What to try when the target map lacks an articulation, for every source
//! map. The rules are data, in `data/fallbacks.toml` (which also documents
//! the format); this module parses them and expands them for one tag. The
//! search that chains them is in [`crate::convert`].

use std::sync::LazyLock;

use serde::Deserialize;

use crate::tags::ArticulationTag;

/// The embedded shared table.
static SHARED: LazyLock<FallbackTable> = LazyLock::new(|| {
    FallbackTable::parse(include_str!("../../../data/fallbacks.toml"))
        .expect("data/fallbacks.toml is embedded at build time and checked by the tests")
});

/// An ordered list of fallback rules.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FallbackTable {
    rules: Vec<Rule>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    from: Pattern,
    /// Substitutes on the same instrument, best first.
    to: Vec<Pattern>,
    /// Substitutes on another instrument.
    #[serde(default)]
    otherwise: Vec<Pattern>,
}

/// A tag with placeholders, e.g. `crash.N-1.*`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
struct Pattern {
    segments: Vec<Segment>,
    /// Ends in `.*`: any further segments, or none.
    rest: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Literal(String),
    /// `N` plus an offset.
    Number(i64),
}

/// The substitutes for one tag.
#[derive(Debug, Default)]
pub(crate) struct Substitutes {
    /// Same instrument, from rules written for exactly this tag.
    pub exact: Vec<ArticulationTag>,
    /// Same instrument, from `.*` rules that carry a remainder over
    /// (`china.2.mute` -> `china.1.mute`).
    pub carried: Vec<ArticulationTag>,
    /// Another instrument.
    pub otherwise: Vec<ArticulationTag>,
}

impl FallbackTable {
    /// The built-in table that applies to every source map.
    pub fn shared() -> &'static FallbackTable {
        &SHARED
    }

    /// Parse a table from TOML text.
    pub fn parse(toml_text: &str) -> Result<Self, toml::de::Error> {
        let table: FallbackTable = toml::from_str(toml_text)?;
        for rule in &table.rules {
            rule.check().map_err(serde::de::Error::custom)?;
        }
        Ok(table)
    }

    /// Expand every rule that matches `tag`, in table order. Numbers above
    /// `max_number` are left out: `N+1` would otherwise never end.
    pub(crate) fn substitutes(&self, tag: &ArticulationTag, max_number: i64) -> Substitutes {
        let mut found = Substitutes::default();
        for rule in &self.rules {
            let Some(bound) = rule.from.bind(tag) else {
                continue;
            };
            let expand = |patterns: &[Pattern]| -> Vec<ArticulationTag> {
                patterns
                    .iter()
                    .filter_map(|p| p.fill(&bound, max_number))
                    .collect()
            };
            let same = expand(&rule.to);
            if bound.rest.is_empty() {
                found.exact.extend(same);
            } else {
                found.carried.extend(same);
            }
            found.otherwise.extend(expand(&rule.otherwise));
        }
        found
    }
}

impl Rule {
    /// Reject rules that could not be expanded, or whose chain could grow a
    /// tag forever.
    fn check(&self) -> Result<(), String> {
        let from = &self.from;
        let numbers = |p: &Pattern| {
            p.segments
                .iter()
                .filter(|s| matches!(s, Segment::Number(_)))
                .count()
        };
        if from
            .segments
            .iter()
            .any(|s| matches!(s, Segment::Number(offset) if *offset != 0))
        {
            return Err(format!("`from` {from} takes a plain N"));
        }
        if numbers(from) > 1 {
            return Err(format!("`from` {from} has more than one N"));
        }
        for to in self.to.iter().chain(&self.otherwise) {
            if numbers(to) > 0 && numbers(from) == 0 {
                return Err(format!("{to} uses N, which `from` {from} does not have"));
            }
            if to.rest && !from.rest {
                return Err(format!("{to} uses .*, which `from` {from} does not have"));
            }
            if to.rest && to.segments.len() > from.segments.len() {
                return Err(format!("{to} is longer than `from` {from}"));
            }
        }
        Ok(())
    }
}

/// What `N` and `.*` stand for in one match.
struct Bound<'a> {
    number: i64,
    rest: &'a [String],
}

impl Pattern {
    fn bind<'a>(&self, tag: &'a ArticulationTag) -> Option<Bound<'a>> {
        let segments = tag.segments();
        if segments.len() < self.segments.len()
            || (!self.rest && segments.len() > self.segments.len())
        {
            return None;
        }
        let (head, rest) = segments.split_at(self.segments.len());
        let mut number = 0;
        for (pattern, segment) in self.segments.iter().zip(head) {
            match pattern {
                Segment::Literal(literal) if literal == segment => {}
                Segment::Literal(_) => return None,
                Segment::Number(_) => number = tag_number(segment)?,
            }
        }
        Some(Bound { number, rest })
    }

    fn fill(&self, bound: &Bound<'_>, max_number: i64) -> Option<ArticulationTag> {
        let mut segments = Vec::with_capacity(self.segments.len() + bound.rest.len());
        for segment in &self.segments {
            segments.push(match segment {
                Segment::Literal(literal) => literal.clone(),
                Segment::Number(offset) => {
                    let number = bound.number + offset;
                    if number < 1 || (*offset > 0 && number > max_number) {
                        return None;
                    }
                    number.to_string()
                }
            });
        }
        if self.rest {
            segments.extend_from_slice(bound.rest);
        }
        ArticulationTag::parse(&segments.join(".")).ok()
    }
}

/// The number a tag segment stands for, if it is one. A map has at most 128
/// notes, so anything longer is a name, not a position to count from.
pub(crate) fn tag_number(segment: &str) -> Option<i64> {
    segment.parse::<u8>().ok().map(i64::from)
}

impl TryFrom<String> for Pattern {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let (body, rest) = match text.strip_suffix(".*") {
            Some(body) => (body, true),
            None => (text.as_str(), false),
        };
        let segments = body
            .split('.')
            .map(|segment| match segment.strip_prefix('N') {
                Some("") => Ok(Segment::Number(0)),
                Some(offset) if offset.starts_with(['+', '-']) => offset
                    .parse::<i32>()
                    .map(|offset| Segment::Number(offset.into()))
                    .map_err(|_| format!("invalid number {segment:?} in {text:?}")),
                _ => ArticulationTag::parse(segment)
                    .map(|_| Segment::Literal(segment.to_owned()))
                    .map_err(|e| format!("{e} (in {text:?})")),
            })
            .collect::<Result<_, String>>()?;
        Ok(Pattern { segments, rest })
    }
}

impl std::fmt::Display for Pattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, segment) in self.segments.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            match segment {
                Segment::Literal(literal) => f.write_str(literal)?,
                Segment::Number(0) => f.write_str("N")?,
                Segment::Number(offset) => write!(f, "N{offset:+}")?,
            }
        }
        if self.rest {
            f.write_str(".*")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::known_family;
    use crate::test_fixtures::t;

    fn texts(tags: &[ArticulationTag]) -> Vec<String> {
        tags.iter().map(ToString::to_string).collect()
    }

    fn table(rule: &str) -> Result<FallbackTable, toml::de::Error> {
        FallbackTable::parse(&format!("[[rules]]\n{rule}"))
    }

    #[test]
    fn placeholders_expand_around_the_number_and_keep_the_rest() {
        let table = table(
            r#"
            from = "china.N.*"
            to = ["china.N-1.*", "china.N+1.*", "china"]
            otherwise = ["crash.N.*"]
        "#,
        )
        .unwrap();
        let plain = table.substitutes(&t("china.2"), 3);
        assert_eq!(texts(&plain.exact), ["china.1", "china.3", "china"]);
        assert_eq!(texts(&plain.otherwise), ["crash.2"]);
        let muted = table.substitutes(&t("china.2.mute"), 3);
        assert!(muted.exact.is_empty());
        assert_eq!(
            texts(&muted.carried),
            ["china.1.mute", "china.3.mute", "china"]
        );
        assert_eq!(texts(&muted.otherwise), ["crash.2.mute"]);
    }

    #[test]
    fn numbers_stay_between_one_and_the_maximum() {
        let table = table(
            r#"from = "crash.N"
            to = ["crash.N-2", "crash.N-1", "crash.N+1"]"#,
        )
        .unwrap();
        assert!(table.substitutes(&t("crash.1"), 1).exact.is_empty());
        // Counting down from above the maximum still works.
        assert_eq!(
            texts(&table.substitutes(&t("crash.9"), 2).exact),
            ["crash.7", "crash.8"]
        );
        // N matches numbers only.
        assert!(table.substitutes(&t("crash.chinese"), 9).exact.is_empty());
    }

    #[test]
    fn rules_that_cannot_expand_or_would_never_end_are_rejected() {
        for rule in [
            r#"from = "crash.N-1"
               to = ["crash.1"]"#,
            r#"from = "crash.N.N"
               to = ["crash.1"]"#,
            r#"from = "crash.1"
               to = ["crash.N"]"#,
            r#"from = "crash.1"
               to = ["crash.2.*"]"#,
            r#"from = "hihat.closed.*"
               to = ["hihat.closed.tip.*"]"#,
            r#"from = "Crash"
               to = ["crash.1"]"#,
            r#"from = "crash.Nx"
               to = ["crash.1"]"#,
            r#"from = "crash.1"
               too = ["crash.2"]"#,
        ] {
            assert!(table(rule).is_err(), "{rule} should be rejected");
        }
    }

    /// `to` stays on one instrument. GM's `crash.chinese` / `crash.splash`
    /// are the only names in another family for the same instrument.
    #[test]
    fn shared_table_changes_instrument_only_in_otherwise() {
        let family = |p: &Pattern| match &p.segments[0] {
            Segment::Literal(family) => family.clone(),
            Segment::Number(_) => panic!("{p} has no family"),
        };
        let aliases = ["crash.chinese", "crash.splash"];
        for rule in &FallbackTable::shared().rules {
            let from = family(&rule.from);
            assert!(known_family(&from), "{}", rule.from);
            for to in rule.to.iter().chain(&rule.otherwise) {
                assert!(known_family(&family(to)), "{to}");
            }
            for to in &rule.to {
                assert!(
                    family(to) == from
                        || aliases.contains(&to.to_string().as_str())
                        || aliases.contains(&rule.from.to_string().as_str()),
                    "{} -> {to} changes the instrument: use `otherwise`",
                    rule.from
                );
            }
        }
    }
}
