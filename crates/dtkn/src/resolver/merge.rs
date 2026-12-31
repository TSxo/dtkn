//! Merge sources into one document, and remember which file each token came
//! from, so that problems can name it.

use std::collections::BTreeMap;
use std::fmt::Display;

use serde_json::Value as Json;

use super::document::Inline;
use super::{Resolver, Source};
use crate::error::Error;
use crate::json::{Object, is_group, merge, without_mark};
use crate::path::{child, names};
use crate::pointer::split;
use crate::position::{Position, Positions};

/// The most times that the sets and contexts of one combination can refer to a
/// set. A real design system does this a few dozen times.
///
/// Without a limit, a small document could have a huge amount of work in it. If
/// each set refers to the one before twice, every level doubles the number of
/// files to load.
const MAX_SETS: usize = 1000;

impl Resolver {
    /// Merge the sources, including those of the sets they refer to.
    /// [`Resolver::parse`] has already checked that these form no cycle.
    pub(super) fn merge<F, E>(
        &self,
        sources: &[Source],
        load: &mut F,
        merged: &mut Merged,
    ) -> Result<(), Error>
    where
        F: FnMut(&str) -> Result<String, E>,
        E: Display,
    {
        for source in sources {
            match source {
                Source::Inline(inline) => merged.add(Object::new(), inline),
                Source::File { path, pointer, overrides } => {
                    // A problem with the whole file names the file, and has no
                    // path.
                    let fail = |message: String| Error::new("", message).in_file(path);

                    let loaded =
                        load(path).map_err(|error| fail(format!("cannot be loaded: {error}")))?;
                    let text = without_mark(&loaded);
                    let document: Json = serde_json::from_str(text)
                        .map_err(|error| Error::syntax(text, &error).in_file(path))?;

                    let found = match pointer {
                        Some(pointer) => document
                            .pointer(pointer)
                            .ok_or_else(|| fail(format!("has nothing at #{pointer}")))?,
                        None => &document,
                    };

                    let Json::Object(tokens) = found else {
                        return Err(fail("must hold a JSON object of tokens".to_owned()));
                    };

                    merged.files.push(Loaded {
                        path: path.clone(),
                        pointer: pointer.clone(),
                        text: text.to_owned(),
                    });
                    let origin = Origin::File(merged.files.len() - 1);
                    record(&mut merged.written, "", tokens, origin);
                    merged.add(tokens.clone(), overrides);
                }
                Source::Set(name) => {
                    merged.sets += 1;

                    if merged.sets > MAX_SETS {
                        let error = Error::new(
                            &format!("sets.{name}"),
                            format!(
                                "sources refer to sets more than {MAX_SETS} times in one combination"
                            ),
                        );

                        return Err(
                            error.place_in(&self.text, |path| path.splitn(2, '.').collect())
                        );
                    }

                    // `parse` has checked that the set exists.
                    self.merge(&self.sets[name], load, merged)?;
                }
            }
        }

        Ok(())
    }
}

/// The merged document, and the source of each path.
#[derive(Default)]
pub(super) struct Merged {
    /// The tokens.
    pub(super) tokens: Object,

    /// The files, in the order merged.
    pub(super) files: Vec<Loaded>,

    /// How many references to sets have been followed.
    sets: usize,

    /// Where the tokens written in the resolver document are, in the order
    /// merged.
    inline: Vec<Vec<String>>,

    /// Where each token and group is written. The whole document has an empty
    /// path.
    written: BTreeMap<String, Written>,
}

impl Merged {
    /// Merge a source on top: the tokens of a file, if it has one, and then
    /// what is written in the resolver document, which replaces the same keys.
    fn add(&mut self, mut tokens: Object, inline: &[Inline]) {
        for Inline { tokens: own, written } in inline {
            self.inline.push(written.clone());

            let origin = Origin::Inline(self.inline.len() - 1);
            record(&mut self.written, "", own, origin);
            tokens.extend(own.clone());
        }

        for (name, value) in tokens {
            merge(&mut self.tokens, &name, value);
        }
    }

    /// Set the position of each problem in `error`. A problem with a token from
    /// a file also gets the file's name. `resolver` is the text of the resolver
    /// document.
    pub(super) fn locate(&self, error: Error, resolver: &str) -> Error {
        let files: Vec<Positions> = self
            .files
            .iter()
            .map(|file| Positions::new(&file.text))
            .collect();

        let resolver = Positions::new(resolver);

        error.locate(|path, within| self.place(path, within, &files, &resolver))
    }

    /// The file and position of the part `within` of the token or group at a
    /// path. If the path has no source, uses the closest parent that has one.
    /// `files` has the positions in each file, and `resolver` those in the
    /// resolver document.
    fn place(
        &self,
        path: &str,
        within: &[String],
        files: &[Positions],
        resolver: &Positions,
    ) -> (Option<String>, Option<Position>) {
        let Some(origin) = self.origin(path, within.first()) else {
            return (None, None);
        };

        let (file, positions, mut segments) = match origin {
            Origin::File(index) => {
                let file = &self.files[index];
                let under = file
                    .pointer
                    .as_ref()
                    .and_then(|pointer| split(pointer))
                    .unwrap_or_default();

                (Some(file.path.clone()), &files[index], under)
            }
            Origin::Inline(index) => (None, resolver, self.inline[index].clone()),
        };

        segments.extend(names(path).into_iter().map(str::to_owned));
        segments.extend(within.iter().cloned());

        (file, positions.find(&segments))
    }

    /// The source of the token or group at a path, or of one of its `$`
    /// properties. `None` if neither it nor any group around it has one.
    fn origin(&self, path: &str, property: Option<&String>) -> Option<Origin> {
        let set = |name| self.written.get(path)?.properties.get(name);

        if let Some(&origin) = property.and_then(set) {
            return Some(origin);
        }

        let mut at = path;

        while !at.is_empty() {
            if let Some(written) = self.written.get(at) {
                return Some(written.last);
            }

            at = at.rfind('.').map_or("", |end| &at[..end]);
        }

        None
    }
}

/// Where a token or group is written.
struct Written {
    /// The last source that has it.
    last: Origin,

    /// For a group, the last source of each of its `$` properties. Sources can
    /// each set some of them. A token comes from one source, so it has none
    /// here.
    properties: BTreeMap<String, Origin>,
}

impl From<Origin> for Written {
    fn from(last: Origin) -> Self {
        Self { last, properties: BTreeMap::new() }
    }
}

/// Where a token or group comes from.
#[derive(Clone, Copy)]
enum Origin {
    /// A file, as an index into [`Merged::files`].
    File(usize),

    /// The resolver document, as an index into [`Merged::inline`].
    Inline(usize),
}

/// A file that was merged, kept for finding the positions of problems.
pub(super) struct Loaded {
    /// The path of the file, as the source names it.
    pub(super) path: String,

    /// The JSON Pointer to the part that was merged, such as `/color`, if not
    /// all of it.
    pub(super) pointer: Option<String>,

    /// The file's text.
    pub(super) text: String,
}

/// Remember that a group, and everything in it, is written in `origin`. The
/// group's path is `path`.
fn record(written: &mut BTreeMap<String, Written>, path: &str, group: &Object, origin: Origin) {
    let own = written
        .entry(path.to_owned())
        .or_insert_with(|| Written::from(origin));

    own.last = origin;

    let is_property = |name: &str| name.starts_with('$') && name != "$root";
    let properties = group.keys().filter(|name| is_property(name));

    own.properties
        .extend(properties.map(|name| (name.clone(), origin)));

    for (name, value) in group.iter().filter(|(name, _)| !is_property(name)) {
        let path = child(path, name);

        match value {
            Json::Object(inner) if is_group(name, inner) => record(written, &path, inner, origin),
            // This replaces what was there, as in the merged document.
            _ => {
                written.insert(path, Written::from(origin));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{files, lines, number, resolver, value};
    use crate::value::Value;

    #[test]
    fn merges_sets_in_order_and_refers_across_files() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": {
                "base": { "sources": [{ "$ref": "ref.json" }, { "$ref": "sys.json" }] },
            },
            "resolutionOrder": [
                { "$ref": "#/sets/base" },
                { "type": "set", "name": "local", "sources": [{ "ref": { "gap": number(8.0) } }] },
            ],
        }));

        let load = files(&[
            (
                "ref.json",
                json!({ "ref": { "gap": number(4.0), "line": number(1.0) } }),
            ),
            (
                "sys.json",
                json!({ "sys": { "spacing": { "$value": "{ref.gap}" } } }),
            ),
        ]);

        let merged = base.resolve(&[], load).expect("resolves");

        assert_eq!(value(&merged, "ref.gap"), &Value::Number(8.0));
        assert_eq!(value(&merged, "ref.line"), &Value::Number(1.0));
        assert_eq!(value(&merged, "sys.spacing"), &Value::Number(8.0));
    }

    #[test]
    fn reports_every_problem_with_its_file() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": {
                "base": { "sources": [{ "$ref": "ref.json" }, { "$ref": "sys.json" }] },
            },
            "resolutionOrder": [{ "$ref": "#/sets/base" }],
        }));

        let load = files(&[
            (
                "ref.json",
                json!({ "ref": { "$type": "number", "gap": { "$value": "wide" } } }),
            ),
            (
                "sys.json",
                json!({ "sys": {
                    "spacing": { "$value": "{ref.gap}" },
                    "missing": { "$value": "{ref.line}" },
                } }),
            ),
        ]);

        let error = base
            .resolve(&[], load)
            .expect_err("ref.gap is not a number");

        assert_eq!(
            lines(&error),
            [
                "ref.json: ref.gap: invalid type: string \"wide\", expected a number",
                "sys.json: sys.missing: refers to ref.line, which is not a token",
            ]
        );
    }

    /// Several files can set the properties of one group.
    #[test]
    fn names_the_file_that_sets_the_property_at_fault() {
        let base = resolver(&json!({
            "version": "2025.10",
            "resolutionOrder": [{
                "type": "set", "name": "all",
                "sources": [{ "$ref": "one.json" }, { "$ref": "two.json" }],
            }],
        }));

        let problems = |one, two| {
            let load = files(&[("one.json", one), ("two.json", two)]);

            lines(&base.resolve(&[], load).expect_err("has a problem"))
        };

        let note = json!({ "color": { "$description": "Colors" } });

        assert_eq!(
            problems(json!({ "color": { "$type": "colour" } }), note.clone()),
            ["one.json: color: $type must be a token type, such as \"color\""]
        );

        assert_eq!(
            problems(json!({ "color": { "$extends": "{gone}" } }), note),
            ["one.json: color: $extends refers to gone, which is not a group"]
        );

        assert_eq!(
            problems(json!({ "$type": "colour" }), json!({})),
            ["one.json: $type must be a token type, such as \"color\""]
        );

        // The second file replaces the token, so nothing in the first counts.
        assert_eq!(
            problems(
                json!({ "gap": { "$type": "number", "$value": 1 } }),
                json!({ "gap": { "$ref": "#/gone/$value" } })
            ),
            ["two.json: gap: refers to #/gone/$value, which does not exist"]
        );
    }

    #[test]
    fn places_problems_with_tokens_written_in_the_resolver() {
        let text = r##"{
  "version": "2025.10",
  "$defs": { "shared": { "gap": { "$type": "number", "$value": "wide" } } },
  "sets": {
    "base": { "sources": [{ "line": { "$type": "number", "$value": true } }] }
  },
  "resolutionOrder": [
    { "$ref": "#/sets/base" },
    { "type": "set", "name": "local", "sources": [{ "$ref": "#/$defs/shared" }] },
    { "type": "set", "name": "late", "sources": [{ "edge": { "$value": "{gone}" } }] }
  ]
}"##;

        let base = crate::Resolver::parse(text).expect("reads");

        let error = base.resolve(&[], files(&[])).expect_err("three bad tokens");
        let places: Vec<String> = error.problems().iter().map(ToString::to_string).collect();

        assert_eq!(
            places,
            [
                "5:58: line: invalid type: boolean `true`, expected a number",
                "3:54: gap: invalid type: string \"wide\", expected a number",
                "10:62: edge: refers to gone, which is not a token",
            ]
        );
    }

    /// Keys beside a `$ref` are in the resolver document, not in what the
    /// `$ref` names.
    #[test]
    fn places_problems_with_keys_beside_a_ref() {
        let text = r##"{
  "version": "2025.10",
  "$defs": { "shared": { "$ref": "a.json", "line": { "$type": "number", "$value": true } } },
  "resolutionOrder": [{ "type": "set", "name": "all", "sources": [
    { "$ref": "#/$defs/shared",
      "gap": { "$type": "number", "$value": "wide" } }
  ] }]
}"##;

        let base = crate::Resolver::parse(text).expect("reads");

        let load = files(&[(
            "a.json",
            json!({ "gap": number(1.0), "line": number(1.0), "edge": { "$value": "{gone}" } }),
        )]);

        let error = base.resolve(&[], load).expect_err("three bad tokens");

        assert_eq!(
            error.to_string(),
            "6:35: gap: invalid type: string \"wide\", expected a number\n\
             3:73: line: invalid type: boolean `true`, expected a number\n\
             a.json:1:87: edge: refers to gone, which is not a token"
        );
    }

    #[test]
    fn reports_a_file_that_cannot_be_loaded() {
        let base = resolver(&json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "gone.json" }] } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }],
        }));

        let error = base
            .resolve(&[], files(&[]))
            .expect_err("gone.json is missing");

        let problem = &error.problems()[0];

        assert_eq!(lines(&error), ["gone.json: cannot be loaded: no such file"]);
        assert_eq!((problem.file(), problem.path()), (Some("gone.json"), ""));
    }

    /// Each set refers to the one before twice, so without a limit the first
    /// would be merged 2^40 times.
    #[test]
    fn stops_at_sets_that_double_at_every_level() {
        let mut document = json!({
            "version": "2025.10",
            "sets": { "s0": { "sources": [{ "$ref": "base.json" }] } },
            "resolutionOrder": [{ "$ref": "#/sets/s40" }],
        });

        for level in 1..=40 {
            let before = json!({ "$ref": format!("#/sets/s{}", level - 1) });

            document["sets"][format!("s{level}")] = json!({ "sources": [before, before] });
        }

        let mut load = files(&[("base.json", json!({ "gap": number(1.0) }))]);
        let mut loaded = 0;

        let error = resolver(&document)
            .resolve(&[], |path: &str| {
                loaded += 1;
                load(path)
            })
            .expect_err("the sets are followed too often");

        let problem = &error.problems()[0];

        assert_eq!(error.problems().len(), 1);
        assert!(problem.path().starts_with("sets.s"), "{error}");
        assert!(problem.position().is_some());

        assert_eq!(
            problem.message(),
            "sources refer to sets more than 1000 times in one combination"
        );

        assert!(loaded < 1000);
    }

    #[test]
    fn decodes_pointers_but_not_file_names() {
        let spaced = resolver(&json!({
            "version": "2025.10",
            "sets": {
                "my set": { "sources": [{ "$ref": "a%20b.json#/my%20tokens" }] },
                "both": { "sources": [{ "$ref": "#/sets/my%20set" }] },
            },
            "resolutionOrder": [{ "$ref": "#/sets/both" }],
        }));

        let load = files(&[("a%20b.json", json!({ "my tokens": { "gap": number(4.0) } }))]);

        let merged = spaced.resolve(&[], load).expect("resolves");

        assert_eq!(value(&merged, "gap"), &Value::Number(4.0));
    }

    #[test]
    fn follows_pointers_overrides_and_parts_of_files() {
        let bundled = resolver(&json!({
            "version": "2025.10",
            "$defs": { "bundled": { "size": number(2.0) } },
            "sets": {
                "base": {
                    "sources": [
                        { "$ref": "#/$defs/bundled" },
                        { "$ref": "file.json#/tokens", "gap": number(6.0) },
                    ],
                    "$extensions": { "org.example": { "note": "ignored" } },
                },
            },
            "modifiers": {
                "theme": {
                    "contexts": {
                        "light": [{ "surface": number(1.0) }],
                        "dark": [{ "surface": number(0.0) }],
                    },
                    "default": "light",
                },
            },
            "resolutionOrder": [
                { "$ref": "#/sets/base" },
                { "$ref": "#/modifiers/theme", "default": "dark" },
            ],
        }));

        let load = files(&[(
            "file.json",
            json!({ "tokens": { "gap": number(4.0), "line": number(1.0) }, "other": {} }),
        )]);

        let merged = bundled.resolve(&[], load).expect("resolves");

        assert_eq!(value(&merged, "size"), &Value::Number(2.0));
        assert_eq!(value(&merged, "gap"), &Value::Number(6.0));
        assert_eq!(value(&merged, "line"), &Value::Number(1.0));
        assert_eq!(value(&merged, "surface"), &Value::Number(0.0));
        assert!(merged.group("other").is_none());
    }
}
