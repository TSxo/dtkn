//! The level and settings of each lint rule, from the `[lint]` table in
//! `dtkn.toml` and from `--allow`, `--warn`, and `--deny`.
//!
//! ```toml
//! [lint]
//! tiers = ["ref", "sys"]              # the layers, starting with the most basic
//!
//! [lint.rules]
//! duplicate-key = "deny"              # fail the check
//! empty-group = "allow"               # do not run the rule
//!
//! [lint.rules.raw-value]              # a rule with other settings
//! level = "warn"
//! exclude = ["sys.motion"]
//!
//! [lint.rules.low-contrast]
//! level = "deny"
//! wcag = "AA"
//! pairs = [
//!   { foreground = "sys.color.text", background = "sys.color.surface" },
//! ]
//! ```
//!
//! The table of a rule can also have `include` and `exclude`, to choose which
//! tokens it reports. Only `low-contrast` takes `pairs` and `wcag`.

use std::collections::BTreeMap;
use std::fmt;

use dtkn::Rule;
use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, Visitor};

use crate::report::{Diagnostic, Severity};

/// What happens when a rule finds something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The rule does not run.
    Allow,

    /// It is a warning. The check fails only with `--deny-warnings`.
    Warn,

    /// It is an error, and the check fails.
    Deny,
}

/// A `[lint]` table.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lint {
    /// The layers of the design system, starting with the most basic, as
    /// patterns.
    #[serde(default)]
    pub tiers: Vec<String>,

    /// The level and settings of each rule.
    #[serde(default, deserialize_with = "rules")]
    pub rules: BTreeMap<Name, Setting>,
}

/// Read `[lint.rules]`. A setting that belongs to a different rule is an error.
fn rules<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<Name, Setting>, D::Error> {
    let rules = BTreeMap::<Name, Setting>::deserialize(deserializer)?;

    for (Name(rule), setting) in &rules {
        if *rule != Rule::LowContrast && (setting.pairs.is_some() || setting.wcag.is_some()) {
            return Err(de::Error::custom(format!(
                "{rule} takes no pairs or wcag; only low-contrast does"
            )));
        }
    }

    Ok(rules)
}

/// Two colors for `low-contrast` to compare.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    /// The token of the color in front, such as text.
    foreground: String,

    /// The token of the color behind it.
    background: String,

    /// Whether this is for large text, which needs less contrast.
    #[serde(default)]
    large: bool,
}

/// The contrast that `low-contrast` requires, as a level of WCAG.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Wcag {
    /// `AA`: 4.5:1 for text, 3:1 for large text.
    #[serde(rename = "AA")]
    Aa,

    /// `AAA`: 7:1 for text, 4.5:1 for large text.
    #[serde(rename = "AAA")]
    Aaa,
}

/// The name of a rule, used as a key in `[lint.rules]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(pub Rule);

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;

        name.parse().map(Self).map_err(de::Error::custom)
    }
}

/// The setting of a rule. It is either a level, such as `"deny"`, or a table
/// with a level and other settings, such as `{ level = "deny", exclude =
/// ["color.overlay"] }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// What happens when the rule finds something.
    pub level: Level,

    /// Report only tokens and groups that match these patterns.
    pub include: Vec<String>,

    /// Don't report tokens and groups that match these patterns.
    pub exclude: Vec<String>,

    /// For `low-contrast`, the colors to compare. This is an `Option` so that
    /// an empty list on another rule is still an error.
    pub pairs: Option<Vec<Pair>>,

    /// For `low-contrast`, the level of WCAG to require.
    pub wcag: Option<Wcag>,
}

impl<'de> Deserialize<'de> for Setting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;

        impl<'de> Visitor<'de> for Read {
            type Value = Setting;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(r#"a level, as "deny", or a table with a level, as { level = "deny" }"#)
            }

            fn visit_str<E: de::Error>(self, level: &str) -> Result<Setting, E> {
                Level::deserialize(de::value::StrDeserializer::<E>::new(level)).map(|level| {
                    Setting {
                        level,
                        include: Vec::new(),
                        exclude: Vec::new(),
                        pairs: None,
                        wcag: None,
                    }
                })
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Setting, A::Error> {
                Table::deserialize(de::value::MapAccessDeserializer::new(map)).map(|table| {
                    Setting {
                        level: table.level,
                        include: table.include,
                        exclude: table.exclude,
                        pairs: table.pairs,
                        wcag: table.wcag,
                    }
                })
            }
        }

        deserializer.deserialize_any(Read)
    }
}

/// The table form of a [`Setting`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    /// What happens when the rule finds something.
    level: Level,

    /// Report only tokens and groups that match these patterns.
    #[serde(default)]
    include: Vec<String>,

    /// Don't report tokens and groups that match these patterns.
    #[serde(default)]
    exclude: Vec<String>,

    /// For `low-contrast`, the colors to compare.
    pairs: Option<Vec<Pair>>,

    /// For `low-contrast`, the level of WCAG to require.
    wcag: Option<Wcag>,
}

/// The level of every rule. A rule that is not set uses its default: warn if it
/// is on by default, and allow if it is not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Levels {
    /// The levels that the configuration or command line sets.
    set: BTreeMap<Rule, Level>,
}

impl Levels {
    /// The levels a `[lint]` table sets.
    pub fn of(lint: &Lint) -> Self {
        Self {
            set: lint
                .rules
                .iter()
                .map(|(name, setting)| (name.0, setting.level))
                .collect(),
        }
    }

    /// Set the level of `rule`, replacing any earlier one.
    pub fn set(&mut self, rule: Rule, level: Level) {
        self.set.insert(rule, level);
    }

    /// The level of `rule`.
    pub fn level(&self, rule: Rule) -> Level {
        let default = if rule.runs_by_default() {
            Level::Warn
        } else {
            Level::Allow
        };

        self.set.get(&rule).copied().unwrap_or(default)
    }

    /// The rules to run and their settings, in the form that the library takes.
    pub fn lints(&self, lint: Option<&Lint>) -> dtkn::Lints {
        let tiers = lint.map(|lint| lint.tiers.clone()).unwrap_or_default();
        let mut lints = dtkn::Lints::default().tiers(tiers);

        for rule in Rule::ALL {
            lints = match self.level(*rule) {
                Level::Allow => lints.allow(*rule),
                Level::Warn | Level::Deny => lints.run(*rule),
            };
        }

        for (Name(rule), setting) in lint.into_iter().flat_map(|lint| &lint.rules) {
            if !setting.include.is_empty() {
                lints = lints.include(*rule, setting.include.clone());
            }

            if !setting.exclude.is_empty() {
                lints = lints.exclude(*rule, setting.exclude.clone());
            }

            if *rule == Rule::LowContrast {
                let mut contrast = lints.low_contrast.clone();

                if let Some(pairs) = &setting.pairs {
                    contrast = contrast.pairs(pairs.iter().map(|pair| {
                        dtkn::Pair::new(&pair.foreground, &pair.background).large(pair.large)
                    }));
                }

                if let Some(wcag) = setting.wcag {
                    contrast = contrast.wcag(match wcag {
                        Wcag::Aa => dtkn::Wcag::Aa,
                        Wcag::Aaa => dtkn::Wcag::Aaa,
                    });
                }

                lints = lints.low_contrast(contrast);
            }
        }

        lints
    }

    /// A warning for each rule that is set to warn or deny but can't run,
    /// because `lints` doesn't have the settings it needs. If the rule is
    /// denied, this is an error.
    pub fn unrunnable(&self, lints: &dtkn::Lints) -> Vec<Diagnostic> {
        self.set
            .iter()
            .filter(|(rule, level)| **level != Level::Allow && !lints.runs(**rule))
            .map(|(rule, level)| {
                let needs = match rule {
                    Rule::LowContrast => "pairs in its table in [lint.rules]",
                    _ => "tiers in [lint]",
                };

                let level = match level {
                    Level::Deny => "deny",
                    Level::Warn | Level::Allow => "warn",
                };

                Diagnostic::about(
                    *rule,
                    format!("{rule} is set to {level} but needs {needs}, so it checks nothing"),
                )
            })
            .collect()
    }

    /// Turn each warning from a denied rule into an error.
    pub fn apply(&self, diagnostics: &mut [Diagnostic]) {
        for diagnostic in diagnostics {
            if diagnostic.severity == Severity::Warning
                && diagnostic
                    .rule
                    .is_some_and(|rule| self.level(rule) == Level::Deny)
            {
                diagnostic.severity = Severity::Error;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dtkn::Rule;

    use super::{Level, Levels, Lint};

    fn read(text: &str) -> Result<Lint, String> {
        toml::from_str(text).map_err(|error| error.message().to_owned())
    }

    #[test]
    fn reads_levels_alone_and_in_tables() {
        let lint = read("[rules]\nduplicate-key = \"deny\"\nempty-group = { level = \"allow\" }\n")
            .expect("reads");

        let levels = Levels::of(&lint);

        assert_eq!(levels.level(Rule::DuplicateKey), Level::Deny);
        assert_eq!(levels.level(Rule::EmptyGroup), Level::Allow);
        assert_eq!(levels.level(Rule::HexMismatch), Level::Warn);

        assert_eq!(
            levels.lints(Some(&lint)),
            dtkn::Lints::default().allow(Rule::EmptyGroup)
        );
    }

    #[test]
    fn reads_what_each_rule_reports_and_runs_rules_off_by_default_only_when_set() {
        let lint = read(
            "[rules]\nraw-value = { level = \"warn\", include = [\"sys\"], exclude = [\"sys.motion\"] }\n",
        )
        .expect("reads");

        assert_eq!(Levels::default().level(Rule::RawValue), Level::Allow);

        assert_eq!(
            Levels::of(&lint).lints(Some(&lint)),
            dtkn::Lints::default()
                .run(Rule::RawValue)
                .include(Rule::RawValue, ["sys"])
                .exclude(Rule::RawValue, ["sys.motion"])
        );
    }

    #[test]
    fn reads_tiers() {
        let lint = read("tiers = [\"ref\", \"sys\"]\n").expect("reads");

        assert_eq!(
            Levels::of(&lint).lints(Some(&lint)),
            dtkn::Lints::default().tiers(["ref", "sys"])
        );
    }

    #[test]
    fn refuses_unknown_rules_levels_and_settings() {
        let message = |text: &str| read(text).expect_err("is refused");

        assert_eq!(
            message("[rules]\nduplicate_key = \"deny\"\n"),
            "unknown rule duplicate_key; did you mean duplicate-key?"
        );

        assert!(
            message("[rules]\nempty-group = \"off\"\n")
                .contains("unknown variant `off`, expected one of `allow`, `warn`, `deny`"),
        );

        assert!(
            message("[rules]\nempty-group = { level = \"deny\", tiers = [] }\n")
                .contains("unknown field `tiers`"),
        );

        assert!(message("[rules]\nempty-group = 2\n").contains("a level, as \"deny\""));
        assert!(message("rule = {}\n").contains("unknown field `rule`"));

        assert_eq!(
            message("[rules]\nraw-value = { level = \"warn\", wcag = \"AA\" }\n"),
            "raw-value takes no pairs or wcag; only low-contrast does"
        );

        assert!(
            message("[rules]\nlow-contrast = { level = \"warn\", wcag = \"aa\" }\n")
                .contains("unknown variant `aa`, expected `AA` or `AAA`"),
        );
    }

    #[test]
    fn reads_pairs_and_a_wcag_level_for_low_contrast() {
        let lint = read(
            "[rules.low-contrast]\nlevel = \"deny\"\nwcag = \"AAA\"\npairs = [\n  \
             { foreground = \"text\", background = \"surface\" },\n  \
             { foreground = \"muted\", background = \"surface\", large = true },\n]\n",
        )
        .expect("reads");

        assert_eq!(
            Levels::of(&lint).lints(Some(&lint)),
            dtkn::Lints::default().low_contrast(
                dtkn::Contrast::default()
                    .pairs([
                        dtkn::Pair::new("text", "surface"),
                        dtkn::Pair::new("muted", "surface").large(true),
                    ])
                    .wcag(dtkn::Wcag::Aaa)
            )
        );
    }
}
