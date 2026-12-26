//! Which rules run, and their settings.

use std::collections::{BTreeMap, BTreeSet};

use super::{Contrast, Rule};
use crate::error::Problem;
use crate::path::matches;

/// Which lint rules to run, and their settings.
///
/// The default runs every rule that is [on by default](Rule::runs_by_default)
/// and has the settings it needs.
///
/// ```
/// use dtkn::{Contrast, Lints, Options, Pair, Rule};
///
/// let lints = Lints::default()
///     .allow(Rule::EmptyGroup)
///     .tiers(["palette", "color"])
///     .run(Rule::RawValue)
///     .exclude(Rule::RawValue, ["color.overlay"])
///     .low_contrast(Contrast::default().pairs([Pair::new("color.text", "color.background")]));
///
/// let options = Options::default().lints(lints);
/// ```
///
/// `include`, `exclude`, and `tiers` take patterns. A pattern is a dotted path.
/// If it names a group, it matches every token in the group, and `*` stands for
/// any one name. [`matches`](crate::matches()) tests one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Lints {
    /// The rules that are turned off. By default, `raw-value` and
    /// `unused-token`.
    pub allowed: BTreeSet<Rule>,

    /// The layers of the design system, starting with the most basic, as
    /// patterns. For example, `["palette", "color"]`.
    ///
    /// [`Rule::TierOrder`], [`Rule::RawValue`], and [`Rule::UnusedToken`] need
    /// them. A token that matches more than one tier belongs to the first.
    /// Tokens in none are not checked.
    pub tiers: Vec<String>,

    /// For each rule, patterns for the only tokens and groups it should report.
    /// A rule that isn't listed reports all of them.
    pub include: BTreeMap<Rule, Vec<String>>,

    /// For each rule, patterns for tokens and groups it should not report.
    pub exclude: BTreeMap<Rule, Vec<String>>,

    /// The colors that [`Rule::LowContrast`] compares.
    pub low_contrast: Contrast,
}

impl Lints {
    /// Turn `rule` off.
    #[must_use]
    pub fn allow(mut self, rule: Rule) -> Self {
        self.allowed.insert(rule);

        self
    }

    /// Turn `rule` on.
    #[must_use]
    pub fn run(mut self, rule: Rule) -> Self {
        self.allowed.remove(&rule);

        self
    }

    /// Set the colors that [`Rule::LowContrast`] compares.
    #[must_use]
    pub fn low_contrast(mut self, settings: Contrast) -> Self {
        self.low_contrast = settings;

        self
    }

    /// Make `rule` report only tokens and groups that match `patterns`.
    #[must_use]
    pub fn include<T: Into<String>>(
        mut self,
        rule: Rule,
        patterns: impl IntoIterator<Item = T>,
    ) -> Self {
        self.include
            .insert(rule, patterns.into_iter().map(Into::into).collect());
        self
    }

    /// Stop `rule` from reporting tokens and groups that match `patterns`.
    #[must_use]
    pub fn exclude<T: Into<String>>(
        mut self,
        rule: Rule,
        patterns: impl IntoIterator<Item = T>,
    ) -> Self {
        self.exclude
            .insert(rule, patterns.into_iter().map(Into::into).collect());
        self
    }

    /// Set the layers of the design system. See [`tiers`](Self::tiers).
    #[must_use]
    pub fn tiers<T: Into<String>>(mut self, tiers: impl IntoIterator<Item = T>) -> Self {
        self.tiers = tiers.into_iter().map(Into::into).collect();

        self
    }

    /// Whether `rule` is on and has the settings it needs.
    #[must_use]
    pub fn runs(&self, rule: Rule) -> bool {
        let configured = match rule {
            Rule::TierOrder | Rule::RawValue | Rule::UnusedToken => !self.tiers.is_empty(),
            Rule::LowContrast => !self.low_contrast.pairs.is_empty(),
            _ => true,
        };

        configured && !self.allowed.contains(&rule)
    }

    /// Keep only the notes that [`include`](Self::include) and
    /// [`exclude`](Self::exclude) allow. A note about the whole document is
    /// always kept.
    pub(crate) fn keep(&self, mut notes: Vec<Problem>) -> Vec<Problem> {
        notes.retain(|note| {
            let path = note.path();

            let Some(rule) = note.rule() else {
                return true;
            };

            let any = |patterns: Option<&Vec<String>>| {
                patterns.map(|patterns| patterns.iter().any(|pattern| matches(pattern, path)))
            };

            path.is_empty()
                || (any(self.include.get(&rule)).unwrap_or(true)
                    && !any(self.exclude.get(&rule)).unwrap_or(false))
        });

        notes
    }
}

impl Default for Lints {
    fn default() -> Self {
        Self {
            allowed: Rule::ALL
                .iter()
                .copied()
                .filter(|rule| !rule.runs_by_default())
                .collect(),
            tiers: Vec::new(),
            include: BTreeMap::new(),
            exclude: BTreeMap::new(),
            low_contrast: Contrast::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Lints;
    use crate::error::Problem;
    use crate::{Contrast, Pair, Rule};

    /// A note from `rule` about the token at `path`.
    fn note(rule: Rule, path: &str) -> Problem {
        Problem::note(path, Vec::new(), rule, "found".to_owned())
    }

    #[test]
    fn runs_the_default_rules_once_they_have_their_settings() {
        let unset = Lints::default();

        let set = Lints::default()
            .tiers(["ref", "sys"])
            .low_contrast(Contrast::default().pairs([Pair::new("text", "surface")]));

        assert!(unset.runs(Rule::EmptyGroup));
        assert!(!unset.runs(Rule::TierOrder));
        assert!(!unset.runs(Rule::LowContrast));

        for &rule in Rule::ALL {
            assert_eq!(set.runs(rule), rule.runs_by_default(), "{rule}");
        }

        let changed = set.allow(Rule::EmptyGroup).run(Rule::RawValue);

        assert!(!changed.runs(Rule::EmptyGroup));
        assert!(changed.runs(Rule::RawValue));
    }

    #[test]
    fn keeps_notes_that_a_rules_patterns_keep() {
        let lints = Lints::default()
            .include(Rule::EmptyGroup, ["sys"])
            .exclude(Rule::EmptyGroup, ["sys.motion"]);

        let kept = lints.keep(vec![
            note(Rule::EmptyGroup, "sys.space"),
            note(Rule::EmptyGroup, "sys.motion.ease"),
            note(Rule::EmptyGroup, "ref.space"),
            note(Rule::EmptyGroup, ""),
            note(Rule::HexMismatch, "ref.space"),
        ]);

        let paths: Vec<_> = kept.iter().map(|note| (note.rule(), note.path())).collect();

        assert_eq!(
            paths,
            [
                (Some(Rule::EmptyGroup), "sys.space"),
                (Some(Rule::EmptyGroup), ""),
                (Some(Rule::HexMismatch), "ref.space"),
            ]
        );
    }
}
