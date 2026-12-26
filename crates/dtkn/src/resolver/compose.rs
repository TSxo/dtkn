//! Resolve one choice of contexts: match the inputs to modifiers, merge the
//! sources, and read the result.

use std::collections::BTreeSet;
use std::fmt::Display;

use super::merge::Merged;
use super::{Modifier, Resolver, Source, Step};
use crate::error::Error;
use crate::pointer::split;
use crate::{Options, Parsed, Rule, lint};

impl Resolver {
    /// Do what [`Resolver::resolve_with`] does, and also return the merged
    /// document, which is needed to find the positions of notes. Rules that
    /// need every context are left to [`Resolver::lint`].
    pub(super) fn compose<F, E>(
        &self,
        inputs: &[(&str, &str)],
        load: &mut F,
        options: &Options,
    ) -> Result<(Parsed, Merged), Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        // Check every input before loading any file, and report all the
        // problems together.
        let mut problems = Vec::new();
        let mut given: Vec<(&str, &str)> = Vec::new();

        for &(input, context) in inputs {
            match find(self.modifiers().map(|(name, _)| (name, name)), input) {
                Ok(Some(name)) if given.iter().any(|&(seen, _)| seen == name) => {
                    problems.push(Error::new(
                        &format!("modifiers.{name}"),
                        "is given more than one input",
                    ));
                }
                Ok(Some(name)) => given.push((name, context)),
                Ok(None) => {
                    problems.push(Error::new("", format!("no modifier is named {input}")));
                }
                Err(names) => problems.push(Error::new(
                    "",
                    format!(
                        "{input} matches the modifiers {}, which differ only in case; \
                         write the name exactly",
                        names.join(" and ")
                    ),
                )),
            }
        }

        let mut chosen = Vec::new();

        for step in &self.order {
            let sources = match step {
                Step::Set { sources, .. } => Ok(sources.as_slice()),
                Step::Modifier { name, modifier } => {
                    let input = given
                        .iter()
                        .find(|&&(seen, _)| seen == name)
                        .map(|&(_, context)| context);

                    modifier.choose(name, input)
                }
            };

            match sources {
                Ok(sources) => chosen.push(sources),
                Err(error) => problems.push(error),
            }
        }

        if !problems.is_empty() {
            return Err(Error::combine(problems));
        }

        let mut merged = Merged::default();

        for sources in chosen {
            self.merge(sources, load, &mut merged)?;
        }

        let place = |error: Error| merged.locate(error, &self.text);

        let mut parsed = crate::parse::read(&merged.tokens, options, lint::Scope::Combination)
            .map(|parsed| parsed.placed(&place))
            .map_err(place)?;

        if let Some(lints) = &options.lints
            && lints.runs(Rule::DuplicateKey)
        {
            let mut seen = BTreeSet::new();
            let mut notes = lint::repeated_in_resolver(&self.text, &self.inline());

            for file in merged
                .files
                .iter()
                .filter(|file| seen.insert((&file.path, &file.pointer)))
            {
                // If a pointer names part of the file, only that part was
                // merged.
                let under = file
                    .pointer
                    .as_ref()
                    .and_then(|pointer| split(pointer))
                    .unwrap_or_default();
                let repeated = crate::lint::repeated_keys(&file.text, &under).into_iter();

                notes.extend(repeated.map(|note| note.in_file(&file.path)));
            }

            parsed.warnings.extend(lints.keep(notes));
        }

        Ok((parsed, merged))
    }
}

impl Modifier {
    /// The sources of the context that `input` names, or of the default
    /// context. Names are matched as in [`find`].
    fn choose(&self, name: &str, input: Option<&str>) -> Result<&[Source], Error> {
        let at = format!("modifiers.{name}");

        let Some(chosen) = input.or(self.default.as_deref()) else {
            return Err(Error::new(
                &at,
                "has no default, so an input must choose a context",
            ));
        };

        let contexts = self
            .contexts
            .iter()
            .map(|(context, sources)| (context.as_str(), sources.as_slice()));

        match find(contexts, chosen) {
            Ok(Some(sources)) => Ok(sources),
            Ok(None) => Err(Error::new(&at, format!("has no context {chosen}"))),
            Err(names) => Err(Error::new(
                &at,
                format!(
                    "has contexts {}, which differ only in case; choose one exactly as written",
                    names.join(" and ")
                ),
            )),
        }
    }
}

/// Find the item named `wanted`. An exact match is best. Otherwise, it is the
/// only name that matches when upper and lower case are ignored, as the
/// specification recommends for inputs. If several match, returns their names
/// as an error.
fn find<'a, T>(
    items: impl IntoIterator<Item = (&'a str, T)>,
    wanted: &str,
) -> Result<Option<T>, Vec<&'a str>> {
    let mut folded = Vec::new();

    for (name, item) in items {
        if name == wanted {
            return Ok(Some(item));
        }

        if name.eq_ignore_ascii_case(wanted) {
            folded.push((name, item));
        }
    }

    if folded.len() > 1 {
        return Err(folded.into_iter().map(|(name, _)| name).collect());
    }

    Ok(folded.pop().map(|(_, item)| item))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{files, lines, number, resolver, themed, value};
    use crate::value::Value;
    use crate::{Lints, Options, Problem, Resolver, Rule};

    #[test]
    fn lints_keys_repeated_in_a_source_once_for_each_file() {
        let base = resolver(&json!({
            "version": "2025.10",
            "resolutionOrder": [
                { "type": "set", "name": "a", "sources": [{ "$ref": "gap.json" }] },
                { "type": "set", "name": "b", "sources": [{ "$ref": "gap.json" }] },
            ],
        }));

        let text = r#"{
  "gap": { "$type": "number", "$value": 1 },
  "gap": { "$type": "number", "$value": 2 }
}"#;

        let load = |_: &str| Ok::<_, String>(text.to_owned());

        let parsed = base
            .resolve_with(&[], load, &Options::default().lint(true))
            .expect("resolves");

        let notes: Vec<String> = parsed.warnings.iter().map(ToString::to_string).collect();

        assert_eq!(
            notes,
            [
                "gap.json:2:3: gap: this key is written again later; only the last is kept, so \
              this one is dropped"
            ]
        );
    }

    #[test]
    fn lints_keys_repeated_in_the_resolver_and_in_the_part_of_a_source_it_merges() {
        let text = r#"{
  "version": "2025.10",
  "version": "2025.10",
  "resolutionOrder": [{ "type": "set", "name": "a", "sources": [{ "$ref": "gap.json#/kept" }] }]
}"#;

        let source = r#"{
  "kept": { "n": { "$type": "number", "$value": 1, "$value": 2 } },
  "other": { "m": 1, "m": 2 }
}"#;

        let base = Resolver::parse(text).expect("reads");
        let load = |_: &str| Ok::<_, String>(source.to_owned());

        let parsed = base
            .resolve_with(&[], load, &Options::default().lint(true))
            .expect("resolves");

        let places: Vec<(Option<&str>, usize, &str)> = parsed
            .warnings
            .iter()
            .map(|note| {
                (
                    note.file(),
                    note.position().map_or(0, |position| position.line),
                    note.path(),
                )
            })
            .collect();

        // The path is the one in the merged document, not in the file.
        assert_eq!(places, [(None, 2, "version"), (Some("gap.json"), 2, "n")]);

        let some = Lints::default().exclude(Rule::DuplicateKey, ["n"]);

        let parsed = base
            .resolve_with(&[], load, &Options::default().lints(some))
            .expect("resolves");

        let paths: Vec<&str> = parsed.warnings.iter().map(Problem::path).collect();

        assert_eq!(paths, ["version"]);
    }

    /// The path is the token's own, even in a context that isn't chosen, so
    /// that `exclude` finds it.
    #[test]
    fn names_tokens_written_in_the_resolver_by_their_own_paths() {
        let text = r##"{
  "version": "2025.10",
  "sets": { "a": { "sources": [{ "ink": { "$type": "number", "$value": 1, "$value": 2 } }] } },
  "modifiers": { "theme": { "default": "light", "contexts": {
    "light": [],
    "dark": [{ "gap": { "$type": "number", "$value": 1 }, "gap": { "$type": "number", "$value": 2 } }]
  } } },
  "resolutionOrder": [{ "$ref": "#/sets/a" }, { "$ref": "#/modifiers/theme" }]
}"##;

        let base = Resolver::parse(text).expect("reads");
        let load = |_: &str| Err::<String, _>("no files");

        let paths = |lints: Lints| {
            base.resolve_with(&[], load, &Options::default().lints(lints))
                .expect("resolves")
                .warnings
                .iter()
                .map(|note| {
                    (
                        note.position().map_or(0, |at| at.line),
                        note.path().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            paths(Lints::default()),
            [(3, "ink".to_owned()), (6, "gap".to_owned())]
        );

        assert_eq!(
            paths(Lints::default().exclude(Rule::DuplicateKey, ["ink"])),
            [(6, "gap".to_owned())]
        );
    }

    #[test]
    fn upgrades_and_lints_sources_noting_the_file_of_each() {
        let base = resolver(&json!({
            "version": "2025.10",
            "resolutionOrder": [{ "type": "set", "name": "base", "sources": [{ "$ref": "old.json" }] }],
        }));

        let load = files(&[(
            "old.json",
            json!({ "gap": { "$type": "dimension", "$value": "4px" }, "empty": {} }),
        )]);

        let options = Options::default().upgrade(true).lint(true);

        let parsed = base.resolve_with(&[], load, &options).expect("resolves");

        let note = |notes: &[crate::Problem]| {
            notes
                .iter()
                .map(|note| {
                    (
                        note.file().map(str::to_owned),
                        note.position().is_some(),
                        note.path().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };

        assert!(
            base.resolve(
                &[],
                files(&[(
                    "old.json",
                    json!({ "gap": { "$type": "dimension", "$value": "4px" } })
                )])
            )
            .is_err()
        );

        assert_eq!(
            note(&parsed.upgrades),
            [(Some("old.json".to_owned()), true, "gap".to_owned())]
        );

        assert_eq!(
            note(&parsed.warnings),
            [(Some("old.json".to_owned()), true, "empty".to_owned())]
        );
    }

    #[test]
    fn chooses_a_context_by_input_in_any_case_or_by_default() {
        let theme = themed(Some("light"));

        let light = theme.resolve(&[], files(&[])).expect("resolves");

        let dark = theme
            .resolve(&[("Theme", "DARK")], files(&[]))
            .expect("resolves");

        assert_eq!(value(&light, "surface"), &Value::Number(1.0));
        assert_eq!(value(&dark, "surface"), &Value::Number(0.0));
    }

    #[test]
    fn prefers_a_name_written_exactly_to_one_differing_in_case() {
        let cased = resolver(&json!({
            "version": "2025.10",
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{ "surface": number(1.0) }],
                        "Light": [{ "surface": number(2.0) }],
                    },
                    "default": "Light",
                },
                "Theme": {
                    "contexts": {
                        "a": [{ "edge": number(1.0) }],
                        "b": [{ "edge": number(2.0) }],
                    },
                    "default": "a",
                },
            },
            "resolutionOrder": [
                { "$ref": "#/modifiers/theme" },
                { "$ref": "#/modifiers/Theme" },
            ],
        }));

        let exact = cased
            .resolve(&[("theme", "light"), ("Theme", "b")], files(&[]))
            .expect("resolves");

        let default = cased.resolve(&[], files(&[])).expect("resolves");

        let ambiguous = cased
            .resolve(&[("THEME", "light"), ("theme", "LIGHT")], files(&[]))
            .expect_err("THEME and LIGHT each match two names");

        assert_eq!(value(&exact, "surface"), &Value::Number(1.0));
        assert_eq!(value(&exact, "edge"), &Value::Number(2.0));
        assert_eq!(value(&default, "surface"), &Value::Number(2.0));

        assert_eq!(
            lines(&ambiguous),
            [
                "THEME matches the modifiers theme and Theme, which differ only in case; \
                 write the name exactly",
                "modifiers.theme: has contexts light and Light, which differ only in case; \
                 choose one exactly as written",
            ]
        );
    }

    #[test]
    fn rejects_two_inputs_for_one_modifier() {
        let theme = themed(Some("light"));

        let twice = theme
            .resolve(&[("theme", "dark"), ("Theme", "light")], files(&[]))
            .expect_err("theme is chosen twice");

        assert_eq!(
            lines(&twice),
            ["modifiers.theme: is given more than one input"]
        );
    }

    #[test]
    fn rejects_inputs_that_name_nothing() {
        let theme = themed(Some("light"));

        let both = theme
            .resolve(&[("density", "high"), ("theme", "dim")], files(&[]))
            .expect_err("no density, and dim is unknown");

        assert_eq!(
            lines(&both),
            [
                "no modifier is named density",
                "modifiers.theme: has no context dim"
            ]
        );
    }

    #[test]
    fn requires_an_input_for_a_modifier_without_a_default() {
        let theme = themed(None);

        let missing = theme.resolve(&[], files(&[])).expect_err("needs an input");

        assert_eq!(
            lines(&missing),
            ["modifiers.theme: has no default, so an input must choose a context"]
        );
    }
}
