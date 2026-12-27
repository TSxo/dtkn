//! Read a token file, or a resolver document and the files it uses.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, mem};

use dtkn::{Options, Parsed, Problem, Resolver};
use serde_json::Value as Json;

use crate::failure::Failure;

/// A document that has been read.
pub enum Source {
    /// A token document, already parsed.
    Tokens(Parsed),

    /// A resolver document. Every combination of contexts uses its source
    /// files, so each file is read only once.
    Resolver {
        /// The resolver document, as read.
        resolver: Resolver,

        /// The path of the resolver document. Its sources start from the same
        /// directory.
        path: PathBuf,

        /// The options for reading the token files.
        options: Options,

        /// The source files read so far.
        files: Files,
    },
}

impl Source {
    /// Read the document at `path`. It is a resolver document if
    /// [`is_resolver`] says so, and a token file otherwise. Problems and notes
    /// name the file.
    pub fn read(path: &Path, options: &Options) -> Result<Self, Failure> {
        let text = read(path)?;
        let file = path.display().to_string();
        let named = |error: dtkn::Error| Failure::Invalid(error.in_file(&file));

        if is_resolver(&text) {
            let resolver = Resolver::parse(&text).map_err(named)?;

            Ok(Self::Resolver {
                resolver,
                path: path.to_owned(),
                options: options.clone(),
                files: Files::default(),
            })
        } else {
            let mut parsed = dtkn::parse_with(&text, options).map_err(named)?;

            let name = |notes: &mut Vec<Problem>| {
                *notes = mem::take(notes)
                    .into_iter()
                    .map(|note| note.in_file(&file))
                    .collect();
            };

            name(&mut parsed.upgrades);
            name(&mut parsed.warnings);

            Ok(Self::Tokens(parsed))
        }
    }

    /// The tokens and the notes about them. `inputs` chooses the contexts of a
    /// resolver document. A token file takes no inputs.
    pub fn tokens(&self, inputs: &[Input]) -> Result<Parsed, Failure> {
        match self {
            Self::Tokens(parsed) if inputs.is_empty() => Ok(parsed.clone()),
            Self::Tokens(_) => Err(Failure::Usage(
                "inputs are only for resolver documents, but this is a token document".to_owned(),
            )),
            Self::Resolver { resolver, path, options, files } => {
                let dir = path.parent().unwrap_or_else(|| Path::new(""));

                let inputs: Vec<(&str, &str)> = inputs
                    .iter()
                    .map(|(name, context)| (name.as_str(), context.as_str()))
                    .collect();

                // The resolver document names its sources relative to itself,
                // so change each to a path from the current directory. A
                // problem with no file is in the resolver document.
                let resolver_file = path.display().to_string();
                let rename = |file: &str| dir.join(file).display().to_string();

                let name = |notes: &mut Vec<Problem>| {
                    *notes = mem::take(notes)
                        .into_iter()
                        .map(|note| note.map_file(rename).in_file(&resolver_file))
                        .collect();
                };

                let mut parsed = resolver
                    .resolve_with(&inputs, |source| files.load(dir, source), options)
                    .map_err(|error| {
                        Failure::Invalid(error.map_files(rename).in_file(&resolver_file))
                    })?;

                name(&mut parsed.upgrades);
                name(&mut parsed.warnings);

                Ok(parsed)
            }
        }
    }

    /// What the lint rules find when they compare the contexts of a resolver
    /// document. Empty for a token file. Also empty if a source cannot be read,
    /// because resolving the contexts reports that.
    pub fn across_contexts(&self) -> Vec<Problem> {
        let Self::Resolver { resolver, path, options, files } = self else {
            return Vec::new();
        };

        let dir = path.parent().unwrap_or_else(|| Path::new(""));
        let resolver_file = path.display().to_string();
        let rename = |file: &str| dir.join(file).display().to_string();

        resolver
            .lint(|source| files.load(dir, source), options)
            .unwrap_or_default()
            .into_iter()
            .map(|note| note.map_file(rename).in_file(&resolver_file))
            .collect()
    }

    /// The token files that a resolver document names. Empty for a token file.
    pub fn files(&self) -> Vec<PathBuf> {
        let Self::Resolver { resolver, path, .. } = self else {
            return Vec::new();
        };

        let dir = path.parent().unwrap_or_else(|| Path::new(""));

        resolver.files().map(|file| dir.join(file)).collect()
    }

    /// The inputs that a resolver document can't do without: the first context
    /// of each modifier that has no default.
    pub fn needed_inputs(&self) -> Vec<Input> {
        let Self::Resolver { resolver, .. } = self else {
            return Vec::new();
        };

        resolver
            .modifiers()
            .filter(|(_, modifier)| modifier.default_context().is_none())
            .filter_map(|(name, modifier)| {
                let context = modifier.contexts().next()?;

                Some((name.to_owned(), context.to_owned()))
            })
            .collect()
    }

    /// Every combination of inputs, with one context of each modifier. A token
    /// file has one combination, with no inputs.
    pub fn combinations(&self) -> Vec<Vec<Input>> {
        let mut combinations = vec![Vec::new()];

        if let Self::Resolver { resolver, .. } = self {
            for (name, modifier) in resolver.modifiers() {
                combinations = combinations
                    .into_iter()
                    .flat_map(|inputs: Vec<Input>| {
                        modifier.contexts().map(move |context| {
                            let mut inputs = inputs.clone();
                            inputs.push((name.to_owned(), context.to_owned()));

                            inputs
                        })
                    })
                    .collect();
            }
        }

        combinations
    }
}

/// The text of each source file, or the reason it could not be read, by the
/// path in the resolver document.
#[derive(Default)]
pub struct Files(RefCell<BTreeMap<String, Result<String, String>>>);

impl Files {
    /// The text of the file `source`, which starts from `dir`. Each file is
    /// read once.
    fn load(&self, dir: &Path, source: &str) -> Result<String, String> {
        self.0
            .borrow_mut()
            .entry(source.to_owned())
            .or_insert_with(|| load(dir, source))
            .clone()
    }
}

/// The name of a modifier and the context to use, such as `theme=dark`.
pub type Input = (String, String);

/// Read a source file. Its path starts from `dir`, where the resolver
/// document is.
fn load(dir: &Path, source: &str) -> Result<String, String> {
    if source.contains("://") {
        return Err(format!("{source} is a URL; only files can be read"));
    }

    fs::read_to_string(dir.join(source)).map_err(|error| error.to_string())
}

/// Whether a text is a resolver document. It is one if it has a
/// `resolutionOrder` list, or a `version` string, which a token file cannot
/// have. A resolver document without a resolution order is then reported as
/// one.
pub fn is_resolver(text: &str) -> bool {
    // Some editors on Windows put a byte order mark at the start.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    serde_json::from_str::<Json>(text).is_ok_and(|json| {
        json.get("resolutionOrder").is_some_and(Json::is_array)
            || json.get("version").is_some_and(Json::is_string)
    })
}

/// Read a file as text.
pub fn read(path: &Path) -> Result<String, Failure> {
    fs::read_to_string(path).map_err(|error| Failure::File { path: path.to_owned(), error })
}

/// Read an input such as `theme=dark`.
pub fn input(text: &str) -> Result<Input, String> {
    match text.split_once('=') {
        Some((name, context)) if !name.is_empty() && !context.is_empty() => {
            Ok((name.to_owned(), context.to_owned()))
        }
        _ => Err(format!("{text} is not name=context, such as theme=dark")),
    }
}

/// Describe where something was found, in as few inputs as possible. `found`
/// has the combinations it was found with, and `all` has every combination. A
/// modifier is left out if all of its contexts give the same result. If no
/// inputs are left, it was found with every combination.
pub fn narrow(found: &[&Vec<Input>], all: &[Vec<Input>]) -> Vec<Vec<Input>> {
    let modifiers = all.first().map_or(0, Vec::len);

    let alike = |i: usize| {
        found.iter().all(|inputs| {
            all.iter()
                .filter(|other| (0..modifiers).all(|j| j == i || other.get(j) == inputs.get(j)))
                .all(|other| found.contains(&other))
        })
    };

    let kept: Vec<usize> = (0..modifiers).filter(|&i| !alike(i)).collect();
    let mut narrowed: Vec<Vec<Input>> = Vec::new();

    for inputs in found {
        let inputs: Vec<Input> = kept
            .iter()
            .filter_map(|&i| inputs.get(i).cloned())
            .collect();

        if !narrowed.contains(&inputs) {
            narrowed.push(inputs);
        }
    }

    narrowed
}

/// Write inputs as text, such as `theme=dark, size=large`.
pub fn describe(inputs: &[Input]) -> String {
    inputs
        .iter()
        .map(|(name, context)| format!("{name}={context}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::{Input, is_resolver, narrow};

    #[test]
    fn tells_a_resolver_document_from_a_token_document() {
        assert!(is_resolver(
            r#"{ "version": "2025.10", "resolutionOrder": [] }"#
        ));

        assert!(is_resolver(r#"{ "version": "2025.10", "sets": {} }"#));

        assert!(!is_resolver(
            r#"{ "version": { "$type": "number", "$value": 1 } }"#
        ));

        assert!(!is_resolver(
            r#"{ "resolutionOrder": { "$type": "number", "$value": 1 } }"#
        ));

        assert!(!is_resolver(r#"{ "color": {} }"#));
    }

    fn inputs(pairs: &[(&str, &str)]) -> Vec<Input> {
        pairs
            .iter()
            .map(|(name, context)| ((*name).to_owned(), (*context).to_owned()))
            .collect()
    }

    #[test]
    fn names_only_the_modifiers_a_finding_depends_on() {
        let all: Vec<Vec<Input>> = [
            ("light", "comfortable"),
            ("light", "compact"),
            ("dark", "comfortable"),
            ("dark", "compact"),
        ]
        .iter()
        .map(|(theme, density)| inputs(&[("theme", theme), ("density", density)]))
        .collect();

        let found =
            |indices: &[usize]| narrow(&indices.iter().map(|&i| &all[i]).collect::<Vec<_>>(), &all);

        assert_eq!(found(&[0, 1]), [inputs(&[("theme", "light")])]);
        assert_eq!(found(&[0, 1, 2, 3]), [inputs(&[])]);

        assert_eq!(
            found(&[0]),
            [inputs(&[("theme", "light"), ("density", "comfortable")])]
        );

        assert_eq!(
            found(&[0, 3]),
            [
                inputs(&[("theme", "light"), ("density", "comfortable")]),
                inputs(&[("theme", "dark"), ("density", "compact")]),
            ]
        );

        assert_eq!(narrow(&[&Vec::new()], &[Vec::new()]), [inputs(&[])]);
    }
}
