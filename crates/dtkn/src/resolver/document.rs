//! A resolver document, and the public functions for resolving it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;

use crate::error::Error;
use crate::json::Object;
use crate::options::Options;
use crate::parse::Parsed;
use crate::tree::Group;

/// A resolver document, which combines token files into themes and other
/// variations.
///
/// It has **sets**, which are always used, and **modifiers**, which are
/// choices. The options of a modifier are its **contexts**. For example, a
/// `theme` modifier may have the contexts `light` and `dark`.
///
/// ```
/// # fn main() -> Result<(), dtkn::Error> {
/// let resolver = dtkn::Resolver::parse(
///     r##"{
///         "version": "2025.10",
///         "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
///         "modifiers": {
///             "theme": {
///                 "contexts": {
///                     "light": [{ "surface": { "$type": "number", "$value": 1 } }],
///                     "dark": [{ "surface": { "$type": "number", "$value": 0 } }]
///                 },
///                 "default": "light"
///             }
///         },
///         "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/theme" }]
///     }"##,
/// )?;
///
/// let load = |path: &str| match path {
///     "base.tokens.json" => Ok(r#"{ "gap": { "$type": "number", "$value": 4 } }"#.to_owned()),
///     _ => Err(format!("no file {path}")),
/// };
///
/// let dark = resolver.resolve(&[("theme", "dark")], load)?;
///
/// assert!(dark.token("gap").is_some());
/// assert_eq!(
///     dark.token("surface").map(|token| &token.value),
///     Some(&dtkn::Value::Number(0.0))
/// );
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Resolver {
    /// The `name` the document gives itself.
    pub(super) name: Option<String>,

    /// The document's `description`.
    pub(super) description: Option<String>,

    /// The sources of each set, by name.
    pub(super) sets: BTreeMap<String, Vec<Source>>,

    /// The document's `modifiers`, including those that `resolutionOrder`
    /// leaves out.
    pub(super) modifiers: BTreeMap<String, Modifier>,

    /// The sets and modifiers of `resolutionOrder`.
    pub(super) order: Vec<Step>,

    /// The text of the document, for finding the positions of tokens written in
    /// it.
    pub(super) text: String,
}

impl Resolver {
    /// Read a resolver document. This doesn't load the token files it names.
    ///
    /// # Errors
    ///
    /// Fails if the document doesn't follow the Resolver module. For example:
    ///
    /// - its version isn't `2025.10`
    /// - a modifier has fewer than two contexts, or a default that doesn't
    ///   exist
    /// - a reference names a set or modifier that doesn't exist, or forms a
    ///   circle
    /// - the resolution order has the same name twice
    ///
    /// The error lists every problem found.
    pub fn parse(text: &str) -> Result<Self, Error> {
        super::read::read(text)
    }

    /// The resolver's `name`.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The resolver's `description`.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The modifiers, with their names, in the order they are applied.
    pub fn modifiers(&self) -> impl Iterator<Item = (&str, &Modifier)> {
        self.order.iter().filter_map(|step| match step {
            Step::Modifier { name, modifier } => Some((name.as_str(), modifier)),
            Step::Set { .. } => None,
        })
    }

    /// The path of each token file that the document names, as it writes them.
    /// Includes the files of every context, and of sets and modifiers that the
    /// resolution order leaves out. Each is listed once, in alphabetical order.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let files: BTreeSet<&str> = self
            .sources()
            .filter_map(|source| match source {
                Source::File { path, .. } => Some(path.as_str()),
                Source::Set(_) | Source::Inline(_) => None,
            })
            .collect();

        files.into_iter()
    }

    /// Where the document has tokens of its own, as keys and array indices.
    pub(super) fn inline(&self) -> Vec<&[String]> {
        self.sources()
            .flat_map(|source| match source {
                Source::File { overrides: inline, .. } | Source::Inline(inline) => {
                    inline.as_slice()
                }
                Source::Set(_) => &[],
            })
            .map(|inline| inline.written.as_slice())
            .collect()
    }

    /// Every source in the document, including those of every context. One that
    /// the resolution order refers to can be here twice.
    fn sources(&self) -> impl Iterator<Item = &Source> {
        let sets = self.order.iter().filter_map(|step| match step {
            Step::Set { sources, .. } => Some(sources),
            Step::Modifier { .. } => None,
        });

        let contexts = self
            .modifiers
            .values()
            .chain(self.modifiers().map(|(_, modifier)| modifier))
            .flat_map(|modifier| &modifier.contexts)
            .map(|(_, sources)| sources);

        self.sets.values().chain(sets).chain(contexts).flatten()
    }

    /// Combine the token files for a choice of contexts, and read the result.
    ///
    /// `inputs` chooses the contexts, such as `[("theme", "dark")]`. A modifier
    /// you leave out uses its default. Upper and lower case don't matter,
    /// unless two names differ only in case.
    ///
    /// `load` returns the text of a token file. It is given the path as the
    /// resolver document writes it, which is relative to that document.
    ///
    /// # Errors
    ///
    /// Fails if:
    ///
    /// - an input doesn't match a modifier or context, or a modifier has two
    ///   inputs
    /// - a modifier has no input and no default
    /// - a file can't be loaded, or isn't a JSON object
    /// - sources refer to sets more than 1,000 times
    /// - the combined document has a problem that [`parse`](crate::parse())
    ///   would report
    pub fn resolve<F, E>(&self, inputs: &[(&str, &str)], load: F) -> Result<Group, Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        self.resolve_with(inputs, load, &Options::default())
            .map(|parsed| parsed.tokens)
    }

    /// Do the same as [`resolve`](Self::resolve), with [`Options`] for linting
    /// and for accepting values from earlier drafts.
    ///
    /// # Errors
    ///
    /// Fails when [`resolve`](Self::resolve) does.
    pub fn resolve_with<F, E>(
        &self,
        inputs: &[(&str, &str)],
        mut load: F,
        options: &Options,
    ) -> Result<Parsed, Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        self.compose(inputs, &mut load, options)
            .map(|(parsed, _)| parsed)
    }
}

/// A choice in a resolver document, such as `theme`, and its contexts, such as
/// `light` and `dark`.
#[derive(Clone, Debug, PartialEq)]
pub struct Modifier {
    /// The modifier's `description`.
    pub(super) description: Option<String>,

    /// The contexts and their sources, in the order written.
    pub(super) contexts: Vec<(String, Vec<Source>)>,

    /// The context to use if no input chooses one.
    pub(super) default: Option<String>,
}

impl Modifier {
    /// The modifier's `description`.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The names of the contexts, in the order written.
    pub fn contexts(&self) -> impl Iterator<Item = &str> {
        self.contexts.iter().map(|(name, _)| name.as_str())
    }

    /// The name of the default context, or of the first if there is none.
    pub(super) fn usual(&self) -> &str {
        self.default_context().unwrap_or(&self.contexts[0].0)
    }

    /// The context that is used if no input chooses one.
    #[must_use]
    pub fn default_context(&self) -> Option<&str> {
        self.default.as_deref()
    }
}

/// One source of tokens.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    /// A token file.
    File {
        /// The path of the file, as written.
        path: String,

        /// A JSON Pointer to the part of the file to use, if not all of it.
        pointer: Option<String>,

        /// The keys beside the `$ref`, which replace the same keys in the file.
        overrides: Vec<Inline>,
    },

    /// Another set of this resolver.
    Set(String),

    /// Tokens written in the resolver document. If there are keys beside a
    /// `$ref` to them, those are listed after them, and replace the same keys.
    Inline(Vec<Inline>),
}

/// Tokens in one place of the resolver document.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Inline {
    /// The tokens.
    pub(super) tokens: Object,

    /// Where they are, as keys and array indices.
    pub(super) written: Vec<String>,
}

/// One item of the resolution order.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    /// A set, with its sources.
    Set {
        /// The set's name.
        name: String,

        /// Its sources, in order.
        sources: Vec<Source>,
    },

    /// A modifier. Only the sources of the chosen context are used.
    Modifier {
        /// The modifier's name.
        name: String,

        /// The modifier.
        modifier: Modifier,
    },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{resolver, resolver_problems, themed};

    #[test]
    fn lists_modifiers_and_contexts_in_the_order_written() {
        let theme = themed(Some("light"));

        let modifiers: Vec<_> = theme.modifiers().map(|(name, _)| name).collect();

        let contexts: Vec<_> = theme
            .modifiers()
            .flat_map(|(_, modifier)| modifier.contexts())
            .collect();

        assert_eq!(modifiers, ["theme"]);
        assert_eq!(contexts, ["light", "dark"]);
    }

    #[test]
    fn lists_each_file_once() {
        let all = resolver(&json!({
            "version": "2025.10",
            "sets": {
                "base": { "sources": [{ "$ref": "b.json#/tokens" }, { "$ref": "#/sets/more" }] },
                "more": { "sources": [{ "$ref": "c.json" }] },
            },
            "modifiers": { "unused": { "contexts": {
                "off": [],
                "on": [{ "$ref": "d.json" }],
            } } },
            "resolutionOrder": [
                { "$ref": "#/sets/base" },
                { "type": "set", "name": "local", "sources": [{ "$ref": "b.json" }] },
                { "type": "modifier", "name": "theme", "contexts": {
                    "light": [{ "ink": { "$type": "number", "$value": 1 } }],
                    "dark": [{ "$ref": "a.json" }],
                } },
            ],
        }));

        assert_eq!(
            all.files().collect::<Vec<_>>(),
            ["a.json", "b.json", "c.json", "d.json"]
        );
    }

    #[test]
    fn rejects_sets_that_include_each_other() {
        let cycle = json!({
            "version": "2025.10",
            "sets": {
                "a": { "sources": [{ "$ref": "#/sets/b" }] },
                "b": { "sources": [{ "$ref": "#/sets/a" }] },
            },
            "resolutionOrder": [{ "$ref": "#/sets/a" }],
        });

        assert_eq!(
            resolver_problems(&cycle),
            ["sets.a: sets form a cycle: a -> b -> a"]
        );
    }
}
