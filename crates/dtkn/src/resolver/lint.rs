//! The lint rules that compare contexts. They find tokens that only some
//! contexts have, and tokens that nothing uses.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt::Display;

use super::merge::Merged;
use super::{Modifier, Resolver, Step};
use crate::budget::Budget;
use crate::error::{Error, Problem};
use crate::json::{Object, is_group, is_token, merge};
use crate::path::child;
use crate::{Options, Parsed, Rule, extend, lint};

impl Resolver {
    /// Run the lint rules that have to compare contexts:
    ///
    /// - [`incomplete-context`](Rule::IncompleteContext)
    /// - [`unused-token`](Rule::UnusedToken)
    ///
    /// It also reports patterns in [`Lints`](crate::Lints) that match no token
    /// in any context. For the other rules, use
    /// [`resolve_with`](Self::resolve_with) for each combination you want to
    /// check.
    ///
    /// If a context can't be resolved, only `incomplete-context` runs.
    /// [`resolve`](Self::resolve) says what is wrong. `load` works as it does
    /// there.
    ///
    /// ```
    /// # fn main() -> Result<(), dtkn::Error> {
    /// let resolver = dtkn::Resolver::parse(
    ///     r##"{
    ///         "version": "2025.10",
    ///         "modifiers": {
    ///             "theme": {
    ///                 "contexts": {
    ///                     "light": [{ "surface": { "$type": "number", "$value": 1 } }],
    ///                     "dark": [
    ///                         { "surface": { "$type": "number", "$value": 0 } },
    ///                         { "scrim": { "$type": "number", "$value": 0.5 } }
    ///                     ]
    ///                 },
    ///                 "default": "light"
    ///             }
    ///         },
    ///         "resolutionOrder": [{ "$ref": "#/modifiers/theme" }]
    ///     }"##,
    /// )?;
    /// let options = dtkn::Options::default().lint(true);
    ///
    /// let notes = resolver.lint(|_: &str| Err("no files"), &options)?;
    ///
    /// assert_eq!(
    ///     notes[0].to_string(),
    ///     "9:27: scrim: is defined in the dark context of theme but not in light"
    /// );
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if a file can't be loaded, or isn't a JSON object.
    pub fn lint<F, E>(&self, mut load: F, options: &Options) -> Result<Vec<Problem>, Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        let Some(lints) = &options.lints else {
            return Ok(Vec::new());
        };
        let mut notes = Vec::new();

        if lints.runs(Rule::IncompleteContext) {
            notes.extend(self.incomplete(&mut load)?);
        }

        let patterns = !lints.tiers.is_empty()
            || lints
                .include
                .values()
                .chain(lints.exclude.values())
                .any(|p| !p.is_empty());

        if patterns && let Some(visits) = self.visits(&mut load, options) {
            let paths: Vec<String> = visits
                .iter()
                .flat_map(|(parsed, _)| lint::paths(&parsed.tokens))
                .collect();

            notes.extend(lint::unmatched(lints, &paths));

            if lints.runs(Rule::UnusedToken) {
                notes.extend(unused(&visits, &lints.tiers, &self.text));
            }
        }

        Ok(lints.keep(notes))
    }

    /// Resolve each context once, with the other modifiers at their defaults,
    /// or their first context if they have none. A combination that comes up
    /// twice is resolved once. A document without modifiers is resolved as it
    /// is. `None` if any of them fails.
    fn visits<F, E>(&self, load: &mut F, options: &Options) -> Option<Vec<(Parsed, Merged)>>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        let modifiers: Vec<(&str, &Modifier)> = self.modifiers().collect();
        let mut visits: Vec<Vec<(&str, &str)>> = Vec::new();

        if modifiers.is_empty() {
            visits.push(Vec::new());
        }

        for (name, modifier) in &modifiers {
            for (context, _) in &modifier.contexts {
                let visit: Vec<(&str, &str)> = modifiers
                    .iter()
                    .map(|(other, them)| {
                        (*other, if other == name { context } else { them.usual() })
                    })
                    .collect();

                if !visits.contains(&visit) {
                    visits.push(visit);
                }
            }
        }

        let plain = Options::default().upgrade(options.upgrade);

        visits
            .iter()
            .map(|visit| self.compose(visit, load, &plain).ok())
            .collect()
    }

    /// A note for each token that some contexts of a modifier have and others
    /// don't. The note is at the first context that has it.
    ///
    /// A token is not reported if every combination has it anyway. That is the
    /// case if a set has it, or if every context of another modifier does.
    ///
    /// A context has the tokens it writes, and those its groups get through
    /// `$extends`. If a group extends one from another modifier, that modifier
    /// uses its default context, or its first if it has none.
    fn incomplete<F, E>(&self, load: &mut F) -> Result<Vec<Problem>, Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        let mut every = Merged::default();

        for step in &self.order {
            if let Step::Set { sources, .. } = step {
                self.merge(sources, load, &mut every)?;
            }
        }

        let sets = every.tokens;
        let modifiers: Vec<(&str, Vec<ContextRead>)> = self
            .modifiers()
            .map(|(name, modifier)| Ok((name, self.contexts(name, modifier, &sets, load)?)))
            .collect::<Result<_, Error>>()?;

        // Every combination has the tokens of the sets, and those that all the
        // contexts of a modifier have.
        let in_sets: BTreeSet<String> = token_paths(&sets, None).into_iter().collect();
        let in_every_context: Vec<BTreeSet<&String>> = modifiers
            .iter()
            .map(|(_, contexts)| in_all(contexts))
            .collect();
        let mut notes = Vec::new();

        for (index, (name, contexts)) in modifiers.iter().enumerate() {
            let in_every_combination = |path: &String| {
                in_sets.contains(path)
                    || in_every_context
                        .iter()
                        .enumerate()
                        .any(|(other, paths)| other != index && paths.contains(path))
            };
            let mut seen = BTreeSet::new();

            for context in contexts {
                let found = context
                    .paths
                    .iter()
                    .filter(|path| !in_every_combination(path) && seen.insert(*path))
                    .filter_map(|path| gap(name, contexts, path))
                    .collect();

                notes.extend(Problem::place_all(found, |error| {
                    context.merged.locate(error, &self.text)
                }));
            }
        }

        Ok(notes)
    }

    /// Read each context of the modifier `name`, and find the tokens it has.
    /// `sets` has the tokens of every set.
    fn contexts<'a, F, E>(
        &self,
        name: &str,
        modifier: &'a Modifier,
        sets: &Object,
        load: &mut F,
    ) -> Result<Vec<ContextRead<'a>>, Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        // The sets, and the usual context of each of the other modifiers.
        let mut others = Merged::default();
        others.tokens.clone_from(sets);

        for (_, other) in self.modifiers().filter(|(other, _)| *other != name) {
            let mut contexts = other.contexts.iter();

            if let Some((_, sources)) = contexts.find(|(name, _)| name == other.usual()) {
                self.merge(sources, load, &mut others)?;
            }
        }

        let around: BTreeSet<String> = token_paths(&others.tokens, None).into_iter().collect();
        let mut contexts = Vec::new();

        for (name, sources) in &modifier.contexts {
            let mut merged = Merged::default();
            self.merge(sources, load, &mut merged)?;

            let mut paths = token_paths(sets, Some(&merged.tokens));
            let mut defined: BTreeSet<String> = paths.iter().cloned().collect();

            // Tokens that this context has only together with the others.
            for path in token_paths(&others.tokens, Some(&merged.tokens)) {
                if !around.contains(&path) && defined.insert(path.clone()) {
                    paths.push(path);
                }
            }

            contexts.push(ContextRead { name, merged, paths, defined });
        }

        Ok(contexts)
    }
}

/// The tokens that every one of these contexts has.
fn in_all<'a>(contexts: &'a [ContextRead]) -> BTreeSet<&'a String> {
    let Some((first, rest)) = contexts.split_first() else {
        return BTreeSet::new();
    };

    first
        .defined
        .iter()
        .filter(|path| rest.iter().all(|context| context.defined.contains(*path)))
        .collect()
}

/// A note that only some contexts of `modifier` have the token at `path`.
/// `None` if they all do.
fn gap(modifier: &str, contexts: &[ContextRead], path: &str) -> Option<Problem> {
    let (with, without): (Vec<&ContextRead>, Vec<&ContextRead>) = contexts
        .iter()
        .partition(|context| context.defined.contains(path));

    if without.is_empty() {
        return None;
    }

    let names = |contexts: &[&ContextRead], conjunction| {
        let names: Vec<&str> = contexts.iter().map(|context| &**context.name).collect();

        lint::listed(&names, conjunction)
    };

    let plural = if with.len() == 1 {
        "context"
    } else {
        "contexts"
    };

    Some(Problem::note(
        path,
        Vec::new(),
        Rule::IncompleteContext,
        format!(
            "is defined in the {} {plural} of {modifier} but not in {}",
            names(&with, "and"),
            names(&without, "or")
        ),
    ))
}

/// A note for each token that nothing refers to in any of `visits`, except in
/// the last of `tiers`. The position comes from the first visit that has the
/// token. `resolver` is the text of the resolver document.
fn unused(visits: &[(Parsed, Merged)], tiers: &[String], resolver: &str) -> Vec<Problem> {
    let mut referenced = BTreeSet::new();
    // Each token to check, with the first visit that has it.
    let mut first: Vec<(String, usize)> = Vec::new();
    let mut seen = BTreeSet::new();

    for (index, (parsed, _)) in visits.iter().enumerate() {
        let all = parsed.tokens.tokens();

        referenced.extend(lint::referenced(&all));

        for path in lint::candidates(tiers, &all) {
            if seen.insert(path.clone()) {
                first.push((path.clone(), index));
            }
        }
    }

    let mut notes = Vec::new();

    for (index, (_, merged)) in visits.iter().enumerate() {
        let found: Vec<Problem> = first
            .iter()
            .filter(|(path, visit)| *visit == index && !referenced.contains(path))
            .map(|(path, _)| lint::unused(path))
            .collect();

        notes.extend(Problem::place_all(found, |error| {
            merged.locate(error, resolver)
        }));
    }

    notes
}

/// One context of a modifier, read for [`Resolver::lint`].
struct ContextRead<'a> {
    /// The context's name.
    name: &'a String,

    /// The merged document for this context.
    merged: Merged,

    /// The path of each token the context has, in the order written.
    paths: Vec<String>,

    /// The same paths as [`paths`](Self::paths), for fast lookup.
    defined: BTreeSet<String>,
}

/// The path of every token in a document, in the order written. `over` is
/// merged on top first, and `$extends` is applied. If that fails, `$extends` is
/// left as it is, because resolving reports the problem.
fn token_paths(tokens: &Object, over: Option<&Object>) -> Vec<String> {
    fn collect(path: &str, group: &Object, found: &mut Vec<String>) {
        for (name, value) in group {
            if name.starts_with('$') && name != "$root" {
                continue;
            }

            let Some(object) = value.as_object() else {
                continue;
            };

            let path = child(path, name);

            if is_token(object) {
                found.push(path);
            } else if is_group(name, object) {
                collect(&path, object, found);
            }
        }
    }

    let mut document = tokens.clone();

    for (name, value) in over.into_iter().flatten() {
        merge(&mut document, name, value.clone());
    }

    let expanded =
        extend::expand(&document, &mut Budget::default()).unwrap_or(Cow::Borrowed(&document));

    let mut found = Vec::new();
    collect("", &expanded, &mut found);

    found
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{files, number, resolver};
    use crate::{Options, Rule};

    #[test]
    fn lints_tokens_some_contexts_define_and_others_do_not() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.json" }] } },
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{ "$ref": "light.json" }],
                        "dark": [{ "$ref": "dark.json" }],
                        "dim": [{ "$ref": "dark.json" }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/theme" }],
        }));

        let load = files(&[
            ("base.json", json!({ "surface": number(1.0) })),
            ("light.json", json!({ "ink": number(0.0) })),
            (
                "dark.json",
                json!({ "ink": number(1.0), "surface": number(0.0), "scrim": { "$root": number(0.5) } }),
            ),
        ]);

        let notes = base
            .lint(load, &Options::default().lint(true))
            .expect("reads");

        let found: Vec<(Option<&str>, String)> = notes
            .iter()
            .map(|note| (note.file(), note.to_string()))
            .collect();

        assert_eq!(
            found,
            [(
                Some("dark.json"),
                "dark.json:1:91: scrim.$root: is defined in the dark and dim contexts of theme but not in \
                 light"
                    .to_owned()
            )]
        );
    }

    /// A context may leave out a token that every combination has anyway,
    /// because a set or every context of another modifier has it. It is not
    /// enough if only some contexts of the other modifier do.
    #[test]
    fn lints_only_tokens_some_combination_leaves_out() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": { "late": { "sources": [{ "$ref": "late.json" }] } },
            "modifiers": {
                "density": {
                    "contexts": {
                        "comfy": [{ "$ref": "comfy.json" }],
                        "compact": [{ "$ref": "compact.json" }],
                    },
                    "default": "comfy",
                },
                "theme": {
                    "contexts": {
                        "light": [{ "$ref": "light.json" }],
                        "dark": [{ "$ref": "dark.json" }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [
                { "$ref": "#/modifiers/density" },
                { "$ref": "#/modifiers/theme" },
                { "$ref": "#/sets/late" },
            ],
        }));

        let load = files(&[
            (
                "comfy.json",
                json!({ "pad": number(1.0), "gap": number(1.0) }),
            ),
            ("compact.json", json!({ "pad": number(2.0) })),
            ("light.json", json!({})),
            (
                "dark.json",
                json!({ "pad": number(3.0), "gap": number(3.0), "glow": number(1.0), "late": number(1.0) }),
            ),
            ("late.json", json!({ "late": number(0.0) })),
        ]);

        let notes: Vec<String> = base
            .lint(load, &Options::default().lint(true))
            .expect("reads")
            .iter()
            .map(|note| format!("{}: {}", note.path(), note.message()))
            .collect();

        assert_eq!(
            notes,
            [
                "gap: is defined in the comfy context of density but not in compact",
                "gap: is defined in the dark context of theme but not in light",
                "glow: is defined in the dark context of theme but not in light",
            ]
        );
    }

    /// A context has the tokens it writes, and those its groups get through
    /// `$extends`, whether the extended group is in the context or in a set.
    #[test]
    fn lints_contexts_with_the_tokens_they_extend() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "shared": { "pad": number(1.0) } }] } },
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{
                            "card": { "pad": number(1.0), "edge": number(1.0) },
                            "button": { "pad": number(1.0) },
                        }],
                        "dark": [{
                            "panel": { "pad": number(2.0), "edge": number(2.0) },
                            "card": { "$extends": "{panel}" },
                            "button": { "$extends": "{shared}" },
                        }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/theme" }],
        }));

        let notes: Vec<String> = base
            .lint(files(&[]), &Options::default().lint(true))
            .expect("reads")
            .iter()
            .map(|note| format!("{}: {}", note.path(), note.message()))
            .collect();

        assert_eq!(
            notes,
            [
                "panel.pad: is defined in the dark context of theme but not in light",
                "panel.edge: is defined in the dark context of theme but not in light",
            ]
        );
    }

    #[test]
    fn follows_extends_to_a_group_from_another_modifier() {
        let base = resolver(&json!({
            "version": "2025.10",
            "modifiers": {
                "density": {
                    "contexts": {
                        "cozy": [{ "box": { "pad": number(1.0) } }],
                        "tight": [{ "box": { "pad": number(2.0) } }],
                    },
                },
                "theme": {
                    "contexts": {
                        "light": [{ "card": { "pad": number(3.0), "edge": number(4.0) } }],
                        "dark": [{ "card": { "$extends": "{box}" } }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [
                { "$ref": "#/modifiers/density" },
                { "$ref": "#/modifiers/theme" },
            ],
        }));

        let notes: Vec<String> = base
            .lint(files(&[]), &Options::default().lint(true))
            .expect("reads")
            .iter()
            .map(|note| format!("{}: {}", note.path(), note.message()))
            .collect();

        assert_eq!(
            notes,
            ["card.edge: is defined in the light context of theme but not in dark"]
        );
    }

    #[test]
    fn lints_contexts_only_when_the_rule_runs() {
        // Only the light context has `scrim`.
        let base = resolver(&json!({
            "version": "2025.10",
            "resolutionOrder": [{ "type": "modifier", "name": "theme", "contexts": {
                "light": [{ "scrim": number(1.0) }],
                "dark": [],
            } }],
        }));

        let found = |options: &Options| base.lint(files(&[]), options).expect("reads").len();
        let allowed = crate::Lints::default().allow(Rule::IncompleteContext);

        assert_eq!(found(&Options::default().lint(true)), 1);
        assert_eq!(found(&Options::default()), 0);
        assert_eq!(found(&Options::default().lints(allowed)), 0);
    }

    #[test]
    fn lints_tokens_no_context_refers_to() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": { "ref": { "sources": [{ "$ref": "ref.json" }] } },
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{ "sys": { "ink": { "$value": "{ref.black}" } } }],
                        "dark": [{ "sys": { "ink": { "$value": "{ref.white}" } } }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [{ "$ref": "#/sets/ref" }, { "$ref": "#/modifiers/theme" }],
        }));

        let load = files(&[(
            "ref.json",
            json!({ "ref": { "black": number(0.0), "white": number(1.0), "gray": number(0.5) } }),
        )]);

        let options = Options::default().lint(true).lints(
            crate::Lints::default()
                .tiers(["ref", "sys"])
                .run(Rule::UnusedToken),
        );

        let notes = base.lint(load, &options).expect("reads");
        let found: Vec<String> = notes.iter().map(ToString::to_string).collect();

        assert_eq!(
            found,
            ["ref.json:1:89: ref.gray: is not referred to by any token"]
        );
    }

    #[test]
    fn lints_no_unused_tokens_when_a_context_does_not_resolve() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": { "ref": { "sources": [{ "ref": { "gray": number(0.5) } }] } },
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{ "sys": { "ink": { "$value": "{ref.gray}" } } }],
                        "dark": [{ "sys": { "ink": { "$value": "{ref.missing}" } } }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [{ "$ref": "#/sets/ref" }, { "$ref": "#/modifiers/theme" }],
        }));

        let options = Options::default().lint(true).lints(
            crate::Lints::default()
                .tiers(["ref", "sys"])
                .run(Rule::UnusedToken),
        );

        let notes = base
            .lint(|_: &str| Err::<String, _>("no files"), &options)
            .expect("reads");

        assert_eq!(notes, []);
    }
}
