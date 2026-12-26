//! The error returned for a document that cannot be read.

use std::collections::HashSet;
use std::fmt;

use crate::json::Object;
use crate::lint::Rule;
use crate::path::names;
use crate::position::{Lines, Position, Positions};

/// Why a document couldn't be read. It lists one or more [`Problem`]s.
///
/// A document is read in stages. If one finds problems, the later ones don't
/// run, so fixing the problems in one stage can reveal more in the next:
///
/// - `$extends`
/// - names and `$` properties
/// - types, references, and values
///
/// Only the first problem of each token or group is listed. If a group has an
/// invalid `$` property, what is inside it isn't checked yet.
///
/// If one mistake causes others, only the first is listed. For example, a token
/// with an invalid value is a problem, but the tokens that refer to it aren't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Never empty.
    problems: Vec<Problem>,
}

impl Error {
    /// An error with one problem.
    pub(crate) fn new(path: &str, message: impl Into<String>) -> Self {
        Self {
            problems: vec![Problem {
                file: None,
                position: None,
                path: path.to_owned(),
                within: Vec::new(),
                parent: None,
                code: None,
                message: message.into(),
            }],
        }
    }

    /// Say that the problem of a new error is at the key `name` inside
    /// `parent`. This is for a name that cannot be found by splitting its path,
    /// such as one with a dot in it.
    pub(crate) fn named(mut self, parent: &str, name: &str) -> Self {
        for problem in &mut self.problems {
            problem.parent = Some(parent.to_owned());
            problem.within = vec![name.to_owned()];
        }

        self
    }

    /// An error with these problems. `problems` must not be empty.
    pub(crate) fn from_problems(problems: Vec<Problem>) -> Self {
        debug_assert!(!problems.is_empty(), "an error needs a problem");

        Self { problems }
    }

    /// Give the problem of a new error a `code`.
    pub(crate) fn coded(mut self, code: Code) -> Self {
        for problem in &mut self.problems {
            problem.code = Some(code);
        }

        self
    }

    /// Combine several errors into one, dropping repeated problems. `errors`
    /// must not be empty.
    pub(crate) fn combine(errors: Vec<Self>) -> Self {
        let mut seen = HashSet::new();

        let problems = errors
            .into_iter()
            .flat_map(|error| error.problems)
            .filter(|problem| seen.insert(problem.clone()))
            .collect();

        Self::from_problems(problems)
    }

    /// Leave out each problem that `$extends` copied from another group, if it
    /// is also listed where it is written. `root` is the document before
    /// anything was copied.
    pub(crate) fn without_copies(mut self, root: &Object) -> Self {
        let is_written = |problem: &Problem| {
            let path = problem.parent.as_deref().unwrap_or(&problem.path);

            let mut keys = names(path)
                .into_iter()
                .chain(problem.within.first().map(String::as_str));

            keys.next()
                .and_then(|name| root.get(name))
                .and_then(|member| keys.try_fold(member, |inside, key| inside.get(key)))
                .is_some()
        };

        let written: HashSet<(String, Vec<String>)> = self
            .problems
            .iter()
            .filter(|problem| is_written(problem))
            .map(|problem| (problem.message.clone(), problem.within.clone()))
            .collect();

        self.problems.retain(|problem| {
            is_written(problem)
                || !written.contains(&(problem.message.clone(), problem.within.clone()))
        });

        self
    }

    /// Point the problem of a new error at one part of the token or group, such
    /// as `$type`, or `$value` and then `color`.
    pub(crate) fn at(mut self, part: &[&str]) -> Self {
        for problem in &mut self.problems {
            problem.within = part.iter().map(|&segment| segment.to_owned()).collect();
        }

        self
    }

    /// Add `segment` to the start of the location of each problem at `path`.
    /// For example, a problem in a border's `color` is inside the token's
    /// `$value`.
    ///
    /// Problems at other paths came from resolving other tokens, so they are
    /// left alone.
    pub(crate) fn inside(mut self, path: &str, segment: &str) -> Self {
        for problem in self
            .problems
            .iter_mut()
            .filter(|problem| problem.path == path)
        {
            problem.within.insert(0, segment.to_owned());
        }

        self
    }

    /// A problem with the JSON syntax of `text`, at the place the parser
    /// reports.
    pub(crate) fn syntax(text: &str, error: &serde_json::Error) -> Self {
        let message = error.to_string();
        let place = format!(" at line {} column {}", error.line(), error.column());
        let message = message.strip_suffix(&place).unwrap_or(&message);

        let mut syntax = Self::new("", message);
        syntax.problems[0].position = Some(Lines::new(text).of_bytes(error.line(), error.column()));

        syntax
    }

    /// Find the line and column in `text` of each problem that has no file or
    /// position. `segments` splits a path into keys and array indices.
    pub(crate) fn place_in(self, text: &str, segments: impl Fn(&str) -> Vec<&str>) -> Self {
        let positions = Positions::new(text);

        self.locate(|path, within| {
            let mut keys: Vec<&str> = segments(path);
            keys.extend(within.iter().map(String::as_str));

            (None, positions.find(&keys))
        })
    }

    /// Set the file and position of each problem that has none. `place` is
    /// given the path of a problem and the part that is wrong.
    pub(crate) fn locate(
        mut self,
        place: impl Fn(&str, &[String]) -> (Option<String>, Option<Position>),
    ) -> Self {
        for problem in self
            .problems
            .iter_mut()
            .filter(|problem| problem.file.is_none())
        {
            let path = problem.parent.as_deref().unwrap_or(&problem.path);
            let (file, position) = place(path, &problem.within);

            problem.file = file;
            problem.position = problem.position.or(position);
        }

        self
    }

    /// Set the file name of every problem that has none. Use this if you read
    /// the document from a file.
    #[must_use]
    pub fn in_file(mut self, file: &str) -> Self {
        self.problems = self
            .problems
            .into_iter()
            .map(|problem| problem.in_file(file))
            .collect();

        self
    }

    /// Change the file name of every problem that has one. For example, turn a
    /// path relative to a resolver document into a full path.
    #[must_use]
    pub fn map_files(mut self, mut rename: impl FnMut(&str) -> String) -> Self {
        self.problems = self
            .problems
            .into_iter()
            .map(|problem| problem.map_file(&mut rename))
            .collect();

        self
    }

    /// The problems, in the order found. There is always at least one.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }
}

/// One problem per line.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, problem) in self.problems.iter().enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }

            write!(f, "{problem}")?;
        }

        Ok(())
    }
}

impl std::error::Error for Error {}

/// A result whose error is an [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// The kind of problem, for kinds that a caller may want to handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    /// Found by this lint rule.
    Lint(Rule),

    /// A value from a draft before 2025.10.
    EarlierDraft,
}

impl Code {
    /// The name users see. For a lint, this is the name of its rule.
    const fn name(self) -> &'static str {
        match self {
            Self::Lint(rule) => rule.name(),
            Self::EarlierDraft => "earlier-draft",
        }
    }
}

impl From<Rule> for Code {
    fn from(rule: Rule) -> Self {
        Self::Lint(rule)
    }
}

/// Something wrong in a document, and where it is.
///
/// [Lint warnings](crate::Options::lints) and notes about
/// [upgraded](crate::Options::upgrade) values are also `Problem`s, although the
/// document could still be read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Problem {
    /// The file the problem is in, for a document a
    /// [`Resolver`](crate::Resolver) loaded.
    file: Option<String>,

    /// The line and column, once found.
    position: Option<Position>,

    /// The dotted path of the token or group. Empty for the document itself.
    path: String,

    /// The keys and array indices of the part that is wrong, starting from
    /// `path`. For example, `$type`, or `$value`, `0`, and `color`. Used only
    /// to find the position.
    within: Vec<String>,

    /// The path of the parent, if the problem is with the key `within[0]` in
    /// it. A name with a dot in it cannot be found by splitting `path`.
    parent: Option<String>,

    /// The kind of problem, for kinds that a caller may want to handle.
    code: Option<Code>,

    /// What is wrong. This follows the path to make a sentence.
    message: String,
}

impl Problem {
    /// A note about the part `within` of the token or group at `path`.
    pub(crate) fn note(
        path: &str,
        within: Vec<String>,
        code: impl Into<Code>,
        message: String,
    ) -> Self {
        Self {
            file: None,
            position: None,
            path: path.to_owned(),
            within,
            parent: None,
            code: Some(code.into()),
            message,
        }
    }

    /// Set the position. Finding positions later does not change it.
    pub(crate) const fn placed(mut self, position: Position) -> Self {
        self.position = Some(position);

        self
    }

    /// Find the position of each note with `place`, which does the same for an
    /// error.
    pub(crate) fn place_all(notes: Vec<Self>, place: impl FnOnce(Error) -> Error) -> Vec<Self> {
        if notes.is_empty() {
            notes
        } else {
            place(Error::from_problems(notes)).problems
        }
    }

    /// Set the problem's file name, if it has none.
    #[must_use]
    pub fn in_file(mut self, file: &str) -> Self {
        if self.file.is_none() {
            self.file = Some(file.to_owned());
        }

        self
    }

    /// Change the problem's file name, if it has one.
    #[must_use]
    pub fn map_file(mut self, rename: impl FnOnce(&str) -> String) -> Self {
        if let Some(file) = &self.file {
            self.file = Some(rename(file));
        }

        self
    }

    /// The kind of problem: the name of a lint rule, such as `duplicate-key`,
    /// or `earlier-draft` for a value from a draft before 2025.10. `None` for
    /// other problems.
    #[must_use]
    pub const fn code(&self) -> Option<&'static str> {
        match self.code {
            Some(code) => Some(code.name()),
            None => None,
        }
    }

    /// The lint rule that found the problem, if one did.
    #[must_use]
    pub const fn rule(&self) -> Option<Rule> {
        match self.code {
            Some(Code::Lint(rule)) => Some(rule),
            _ => None,
        }
    }

    /// The file the problem is in, as the resolver document names it.
    ///
    /// `None` if the document didn't come from a [`Resolver`](crate::Resolver),
    /// or if the problem is in the resolver document itself.
    #[must_use]
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }

    /// The line and column of the problem. This is the exact part that is
    /// wrong, if possible, or else the token or group.
    ///
    /// `None` if the problem is with the document as a whole, or if the place
    /// isn't known.
    #[must_use]
    pub const fn position(&self) -> Option<Position> {
        self.position
    }

    /// The path of the token or group, such as `color.accent`. Empty if the
    /// problem is with the document as a whole.
    #[must_use]
    pub const fn path(&self) -> &str {
        self.path.as_str()
    }

    /// What is wrong, without the path.
    #[must_use]
    pub const fn message(&self) -> &str {
        self.message.as_str()
    }
}

/// Written as `file:line:column: path: message`, like compiler errors. Parts
/// that are empty or not known are left out.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = match (&self.file, self.position) {
            (Some(file), Some(Position { line, column })) => format!("{file}:{line}:{column}"),
            (Some(file), None) => file.clone(),
            (None, Some(Position { line, column })) => format!("{line}:{column}"),
            (None, None) => String::new(),
        };

        for part in [place.as_str(), self.path.as_str()] {
            if !part.is_empty() {
                write!(f, "{part}: ")?;
            }
        }

        f.write_str(&self.message)
    }
}

#[cfg(test)]
impl Problem {
    /// The problem as text, without its position.
    pub(crate) fn unplaced(&self) -> String {
        Self { position: None, ..self.clone() }.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_problems_without_repeats_and_locates_them() {
        let error = Error::combine(vec![
            Error::new("a", "first"),
            Error::combine(vec![Error::new("b.c", "second"), Error::new("a", "first")]),
            Error::new("", "third"),
        ]);

        let located =
            error.locate(|path, _| (path.starts_with('b').then(|| "b.json".to_owned()), None));

        assert_eq!(located.to_string(), "a: first\nb.json: b.c: second\nthird");
        assert_eq!(located.problems()[1].file(), Some("b.json"));
    }
}

#[cfg(test)]
mod placing {
    use crate::{Position, Resolver, parse};

    /// Each problem as text, with its position.
    fn shown(error: &crate::Error) -> Vec<String> {
        error.problems().iter().map(ToString::to_string).collect()
    }

    /// Each problem's path, and the text from its position to the end of the
    /// line.
    fn pointed<'t>(text: &'t str, error: &crate::Error) -> Vec<(String, &'t str)> {
        error
            .problems()
            .iter()
            .map(|problem| {
                let Position { line, column } = problem.position().expect("each is placed");
                let line = text.lines().nth(line - 1).expect("the line exists");

                let start = line
                    .char_indices()
                    .nth(column - 1)
                    .map_or(line.len(), |(at, _)| at);

                (problem.path().to_owned(), &line[start..])
            })
            .collect()
    }

    #[test]
    fn places_problems_with_names_and_properties_at_their_keys() {
        let text = r#"{
  "a": { "$type": "colour", "$value": 1 },
  "b": { "$type": "number", "$value": 1, "$note": "x" },
  "c": { "$type": "number", "$value": 1, "inner": {} }
}"#;

        let error = parse(text).expect_err("each token is invalid");

        assert_eq!(
            pointed(text, &error),
            [
                ("a".to_owned(), r#""$type": "colour", "$value": 1 },"#),
                ("b".to_owned(), r#""$note": "x" },"#),
                ("c".to_owned(), r#""inner": {} }"#),
            ]
        );
    }

    #[test]
    fn places_a_name_with_a_dot_at_its_key() {
        let text = r#"{
  "group": {
    "a.b": { "$type": "number", "$value": 1 }
  }
}"#;

        let error = parse(text).expect_err("a.b is not a name");

        assert_eq!(
            pointed(text, &error),
            [(
                "group.a.b".to_owned(),
                r#""a.b": { "$type": "number", "$value": 1 }"#
            )]
        );
    }

    #[test]
    fn places_problems_with_values_at_the_part_at_fault() {
        let text = r##"{
  "ink": { "$type": "color", "$value": "#000" },
  "text": { "$value": "{paper}" },
  "black": { "$type": "color", "$value": { "colorSpace": "srgb", "components": [0, 0, 0] } },
  "size": { "$type": "number", "$ref": "#/black/$value" },
  "lift": {
    "$type": "shadow",
    "$value": [
      { "color": { "colorSpace": "srgb", "components": [0, 0, 0] }, "offsetX": "{nope}", "offsetY": "{nope}", "blur": "{nope}", "spread": "{nope}" }
    ]
  },
  "dash": { "$type": "strokeStyle", "$value": { "dashArray": [{ "$ref": "#/gone/$value" }], "lineCap": "round" } }
}"##;

        let error = parse(text).expect_err("each token is invalid");
        let found = pointed(text, &error);

        let at = |path: &str| {
            found.iter().find(|(found, _)| found == path).map_or_else(
                || panic!("no problem at {path}: {found:?}"),
                |(_, rest)| *rest,
            )
        };

        assert!(
            at("ink").starts_with(r##""$value": "#000""##),
            "{}",
            at("ink")
        );

        assert!(
            at("text").starts_with(r#""$value": "{paper}""#),
            "{}",
            at("text")
        );

        assert!(
            at("size").starts_with(r#""$type": "number""#),
            "{}",
            at("size")
        );

        assert!(
            at("lift").starts_with(r#""offsetX": "{nope}""#),
            "{}",
            at("lift")
        );

        assert!(
            at("dash").starts_with(r##"{ "$ref": "#/gone"##),
            "{}",
            at("dash")
        );
    }

    #[test]
    fn places_problems_with_extensions_at_the_extends() {
        let text = r#"{
  "wide": {
    "$extends": "{narrow}"
  }
}"#;

        let error = parse(text).expect_err("narrow does not exist");

        assert_eq!(
            pointed(text, &error),
            [("wide".to_owned(), r#""$extends": "{narrow}""#)]
        );
    }

    #[test]
    fn places_a_syntax_error_where_the_parser_stopped() {
        let error = parse("{\n  \"a\": 1,\n}").expect_err("a trailing comma is not JSON");
        let problem = &error.problems()[0];

        assert_eq!(problem.position(), Some(Position { line: 3, column: 1 }));

        assert!(
            !problem.message().contains(" at line "),
            "{}",
            problem.message()
        );
    }

    #[test]
    fn places_resolver_problems_in_the_resolver_and_in_its_files() {
        let invalid = Resolver::parse(
            r##"{
  "version": "2025.10",
  "sets": {
    "base": { "sources": [{ "$ref": "tokens.json#/brand" }] },
    "broken": { "sources": [{ "$ref": "#/modifiers/none" }] }
  },
  "resolutionOrder": [{ "$ref": "#/sets/base" }]
}"##,
        );

        let valid = Resolver::parse(
            r##"{
  "version": "2025.10",
  "sets": { "base": { "sources": [{ "$ref": "tokens.json#/brand" }] } },
  "resolutionOrder": [{ "$ref": "#/sets/base" }]
}"##,
        )
        .expect("the resolver is valid");

        let tokens = "{\n  \"brand\": {\n    \"gap\": { \"$value\": 4 }\n  }\n}";

        let read = invalid.expect_err("broken refers to no modifier");

        let loaded = valid
            .resolve(&[], |_| Ok::<_, String>(tokens.to_owned()))
            .expect_err("gap has no type");

        assert_eq!(
            read.problems()[0].position(),
            Some(Position { line: 5, column: 29 })
        );

        assert_eq!(
            shown(&loaded),
            ["tokens.json:3:5: gap: has no $type, and no group above it sets one"]
        );
    }
}
