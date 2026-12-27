//! Read a resolver document: its sets, modifiers, and resolution order. Every
//! reference between them is followed and checked.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value as Json;

use super::document::Inline;
use super::reference::{
    check_target, fragment, named, reference, refers_to_one_of, with_overrides,
};
use super::{Modifier, Resolver, Source, Step};
use crate::error::Error;
use crate::json::{Object, without_mark};
use crate::pointer::{join, split};
use crate::strict;

/// The version of the resolver format that this crate reads.
const VERSION: &str = "2025.10";

/// The document, before its parts are checked. Sets and modifiers stay as JSON,
/// because a source can point to any place in it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Document {
    /// `name`.
    name: Option<String>,

    /// `version`, which must be `2025.10`.
    version: String,

    /// `description`.
    description: Option<String>,

    /// `sets`, by name.
    #[serde(default)]
    sets: BTreeMap<String, Json>,

    /// `modifiers`, by name.
    #[serde(default)]
    modifiers: BTreeMap<String, Json>,

    /// `resolutionOrder`.
    resolution_order: Vec<Json>,

    /// `$schema`, which the specification allows and this crate ignores.
    #[serde(rename = "$schema")]
    _schema: Option<IgnoredAny>,

    /// `$defs`. The specification says to ignore it, but sources can point into
    /// it.
    #[serde(rename = "$defs")]
    _defs: Option<IgnoredAny>,
}

/// A set, either in `sets` or written in the resolution order.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetShape {
    /// `name`, for a set written in the resolution order.
    name: Option<String>,

    /// `type`, which must be `set` if it is there.
    #[serde(rename = "type")]
    kind: Option<String>,

    /// `description`, which this crate ignores.
    #[serde(rename = "description")]
    _description: Option<String>,

    /// The sources, in order.
    sources: Vec<Json>,

    /// Data for other tools, which this crate ignores.
    #[serde(default, rename = "$extensions", deserialize_with = "extensions")]
    _extensions: Option<Object>,
}

/// A modifier, either in `modifiers` or written in the resolution order.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModifierShape {
    /// `name`, for a modifier written in the resolution order.
    name: Option<String>,

    /// `type`, which must be `modifier` if it is there.
    #[serde(rename = "type")]
    kind: Option<String>,

    /// `description`.
    description: Option<String>,

    /// The contexts, in the order written. Each is a list of sources.
    contexts: Object,

    /// The context to use if no input chooses one.
    default: Option<String>,

    /// Data for other tools, which this crate ignores.
    #[serde(default, rename = "$extensions", deserialize_with = "extensions")]
    _extensions: Option<Object>,
}

/// Read `$extensions`. If it is not an object, the message names it, which
/// serde's own message would not.
fn extensions<'de, D>(deserializer: D) -> Result<Option<Object>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match Json::deserialize(deserializer)? {
        Json::Object(object) => Ok(Some(object)),
        _ => Err(serde::de::Error::custom("$extensions must be an object")),
    }
}

/// Reads sets, modifiers, and sources, looking up references in the document.
struct Reader<'a> {
    /// The resolver document as JSON.
    document: &'a Json,

    /// The document's `sets`.
    sets: &'a BTreeMap<String, Json>,

    /// The document's `modifiers`.
    modifiers: &'a BTreeMap<String, Json>,
}

impl Reader<'_> {
    /// Read a set, and return its sources and its name, if it has one.
    /// `written` is the place of the set in the document.
    fn set(
        &self,
        json: &Json,
        at: &str,
        written: &[String],
    ) -> Result<(Option<String>, Vec<Source>), Error> {
        let shape: SetShape =
            strict::read(json).map_err(|error| Error::new(at, error.to_string()))?;
        let sources = self.sources(
            &shape.sources,
            &format!("{at}.sources"),
            &within(written, &["sources"]),
        )?;

        if shape.kind.as_deref().is_some_and(|kind| kind != "set") {
            return Err(Error::new(at, "has a type other than set"));
        }

        Ok((shape.name, sources))
    }

    /// Read a modifier, and return its name, if it has one. `written` is the
    /// place of the modifier in the document.
    fn modifier(
        &self,
        json: &Json,
        at: &str,
        written: &[String],
    ) -> Result<(Option<String>, Modifier), Error> {
        let shape: ModifierShape =
            strict::read(json).map_err(|error| Error::new(at, error.to_string()))?;

        if shape.kind.as_deref().is_some_and(|kind| kind != "modifier") {
            return Err(Error::new(at, "has a type other than modifier"));
        }

        let mut contexts = Vec::new();

        for (context, sources) in shape.contexts {
            let at = format!("{at}.contexts.{context}");
            let Json::Array(sources) = sources else {
                return Err(Error::new(&at, "must be a list of sources"));
            };
            let sources = self.sources(&sources, &at, &within(written, &["contexts", &context]))?;

            contexts.push((context, sources));
        }

        let modifier = Modifier {
            description: shape.description,
            contexts,
            default: shape.default,
        };

        modifier.check(at)?;

        Ok((shape.name, modifier))
    }

    /// Read a list of sources. `at` is its path in messages, such as
    /// `sets.base.sources`, and `written` is its place in the document.
    fn sources(&self, items: &[Json], at: &str, written: &[String]) -> Result<Vec<Source>, Error> {
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let written = within(written, &[&index.to_string()]);

                self.source(item, &format!("{at}[{index}]"), &mut Vec::new(), written)
            })
            .collect()
    }

    /// Read one source: tokens, or a reference to a file, a set, or tokens
    /// elsewhere in the document. `stack` has the pointers being followed, to
    /// find cycles. `written` is the place of the source in the document.
    fn source(
        &self,
        item: &Json,
        at: &str,
        stack: &mut Vec<String>,
        written: Vec<String>,
    ) -> Result<Source, Error> {
        let Json::Object(object) = item else {
            return Err(Error::new(at, "must be an object: tokens, or a $ref"));
        };

        let Some((target, overrides)) = reference(object, at)? else {
            let tokens = object.clone();

            return Ok(Source::Inline(vec![Inline { tokens, written }]));
        };
        let beside = !overrides.is_empty();
        let own = Inline { tokens: overrides, written };

        let Some(after) = target.strip_prefix('#') else {
            let (path, pointer) = target.split_once('#').unwrap_or((target, ""));
            let pointer = fragment(pointer, target, at)?;

            let overrides = if beside { vec![own] } else { Vec::new() };

            return Ok(Source::File { path: path.to_owned(), pointer, overrides });
        };

        let Some(pointer) = fragment(after, target, at)? else {
            return Err(Error::new(
                at,
                "refers to #, the whole resolver document, which is not a source",
            ));
        };

        check_target(&pointer, target, at)?;

        if let Some(name) = named(&pointer, "sets") {
            if beside {
                return Err(keys_beside_set(at));
            }

            if !self.sets.contains_key(&name) {
                return Err(Error::new(
                    at,
                    format!("refers to {target}, which is not defined"),
                ));
            }

            return Ok(Source::Set(name));
        }

        if stack.iter().any(|seen| seen == target) {
            stack.push(target.to_owned());
            return Err(Error::new(
                at,
                format!("references form a cycle: {}", stack.join(" -> ")),
            ));
        }

        let Some(found) = self.document.pointer(&pointer) else {
            return Err(Error::new(
                at,
                format!("refers to {target}, which does not exist"),
            ));
        };

        let written = split(&pointer).unwrap_or_default();

        stack.push(target.to_owned());
        let source = self.source(found, at, stack, written);
        stack.pop();

        let mut source = source?;

        if beside {
            match &mut source {
                Source::File { overrides: inline, .. } | Source::Inline(inline) => inline.push(own),
                Source::Set(_) => return Err(keys_beside_set(at)),
            }
        }

        Ok(source)
    }

    /// Read one item of the resolution order: a set or modifier, or a reference
    /// to one. `written` is the place of the item in the document.
    fn step(&self, item: &Json, at: &str, written: &[String]) -> Result<Step, Error> {
        let Json::Object(object) = item else {
            return Err(Error::new(at, "must be an object"));
        };

        let Some((target, overrides)) = reference(object, at)? else {
            return match object.get("type").and_then(Json::as_str) {
                Some("set") => match self.set(item, at, written)? {
                    (Some(name), sources) => Ok(Step::Set { name, sources }),
                    (None, _) => Err(Error::new(at, "is written inline, so it needs a name")),
                },
                Some("modifier") => match self.modifier(item, at, written)? {
                    (Some(name), modifier) => Ok(Step::Modifier { name, modifier }),
                    (None, _) => Err(Error::new(at, "is written inline, so it needs a name")),
                },
                _ => Err(Error::new(
                    at,
                    "must be a $ref, or a set or modifier written inline with a type",
                )),
            };
        };

        let pointer = target
            .strip_prefix('#')
            .map(|after| fragment(after, target, at))
            .transpose()?
            .flatten()
            .unwrap_or_default();

        let undefined = || Error::new(at, format!("refers to {target}, which is not defined"));

        if let Some(name) = named(&pointer, "sets") {
            let set = self.sets.get(&name).ok_or_else(undefined)?;

            // If there are sources beside the reference, they replace the
            // set's.
            let from = if overrides.contains_key("sources") {
                written.to_owned()
            } else {
                keys(&["sets", &name])
            };

            let (_, sources) = self.set(&with_overrides(set, overrides, at)?, at, &from)?;

            return Ok(Step::Set { name, sources });
        }

        if let Some(name) = named(&pointer, "modifiers") {
            let modifier = self.modifiers.get(&name).ok_or_else(undefined)?;

            let from = if overrides.contains_key("contexts") {
                written.to_owned()
            } else {
                keys(&["modifiers", &name])
            };

            let (_, modifier) =
                self.modifier(&with_overrides(modifier, overrides, at)?, at, &from)?;

            return Ok(Step::Modifier { name, modifier });
        }

        Err(Error::new(
            at,
            format!(
                "refers to {target}; the resolution order may refer only to #/sets/<name> and #/modifiers/<name>"
            ),
        ))
    }
}

/// Read a resolver document, as [`Resolver::parse`] does, and find the position
/// of each problem.
pub(super) fn read(text: &str) -> Result<Resolver, Error> {
    let text = without_mark(text);
    let json: Json = serde_json::from_str(text).map_err(|error| Error::syntax(text, &error))?;

    document(&json, text).map_err(|error| error.place_in(text, |path| segments(path, &json)))
}

/// The keys and indices in a problem's path. For example,
/// `sets.base.sources[0]` has `sets`, `base`, `sources`, and `0`. Stops at the
/// first one that `json`, the resolver document, doesn't have.
///
/// A name can have a dot in it, such as `brand.v2`. If several keys fit, the
/// longest is used.
fn segments<'p>(mut path: &'p str, mut json: &Json) -> Vec<&'p str> {
    let mut segments = Vec::new();

    while !path.is_empty() {
        let next = match json {
            Json::Object(object) => {
                let path = path.strip_prefix('.').unwrap_or(path);

                let fits = |name: &str| {
                    path.strip_prefix(name)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
                };

                object
                    .iter()
                    .filter(|(name, _)| fits(name))
                    .max_by_key(|(name, _)| name.len())
                    .map(|(name, inside)| (path.split_at(name.len()), inside))
            }
            Json::Array(items) => path
                .strip_prefix('[')
                .and_then(|path| path.split_once(']'))
                .and_then(|(index, rest)| {
                    let inside = items.get(index.parse::<usize>().ok()?)?;

                    Some(((index, rest), inside))
                }),
            _ => None,
        };

        let Some(((segment, rest), inside)) = next else {
            break;
        };

        segments.push(segment);
        (path, json) = (rest, inside);
    }

    segments
}

/// The problem with a source that has keys beside a reference to a set.
fn keys_beside_set(at: &str) -> Error {
    Error::new(at, "keys beside a reference to a set are not supported")
}

/// Read the resolver document `json`, which is written as `text`. Problems have
/// no position yet.
fn document(json: &Json, text: &str) -> Result<Resolver, Error> {
    let document: Document =
        strict::read(json).map_err(|error| Error::new("", error.to_string()))?;

    if document.version != VERSION {
        return Err(Error::new(
            "version",
            format!("must be \"{VERSION}\", not \"{}\"", document.version),
        ));
    }

    let reader = Reader {
        document: json,
        sets: &document.sets,
        modifiers: &document.modifiers,
    };

    let mut problems = Vec::new();
    let mut sets = BTreeMap::new();
    let mut modifiers = BTreeMap::new();

    // The sets and modifiers that are not valid. Their problems are reported
    // once, not each time they are used.
    let mut invalid = BTreeSet::new();

    for (name, set) in &document.sets {
        match reader.set(set, &format!("sets.{name}"), &keys(&["sets", name])) {
            Ok((_, sources)) => {
                sets.insert(name.clone(), sources);
            }
            Err(error) => {
                problems.push(error);
                invalid.insert(join("#/sets", name));
            }
        }
    }

    for (name, modifier) in &document.modifiers {
        match reader.modifier(
            modifier,
            &format!("modifiers.{name}"),
            &keys(&["modifiers", name]),
        ) {
            Ok((_, modifier)) => {
                modifiers.insert(name.clone(), modifier);
            }
            Err(error) => {
                problems.push(error);
                invalid.insert(join("#/modifiers", name));
            }
        }
    }

    if document.resolution_order.is_empty() {
        problems.push(Error::new(
            "resolutionOrder",
            "must list at least one set or modifier",
        ));
    }

    let mut order: Vec<Step> = Vec::new();
    // Whether each item in `order` is written there, instead of being a
    // reference.
    let mut inline: Vec<bool> = Vec::new();

    for (index, item) in document.resolution_order.iter().enumerate() {
        let at = format!("resolutionOrder[{index}]");
        let written_inline = item.get("$ref").is_none();

        match reader.step(item, &at, &keys(&["resolutionOrder", &index.to_string()])) {
            Ok(step)
                if order.iter().zip(&inline).any(|(seen, &seen_inline)| {
                    repeats(seen, seen_inline, &step, written_inline)
                }) =>
            {
                problems.push(Error::new(&at, format!("repeats the name {}", step.name())));
            }
            Ok(step) => {
                order.push(step);
                inline.push(written_inline);
            }
            Err(_) if refers_to_one_of(item, &invalid) => {}
            Err(error) => problems.push(error),
        }
    }

    if !problems.is_empty() {
        return Err(Error::combine(problems));
    }

    let mut acyclic = BTreeSet::new();

    for name in sets.keys() {
        check_cycles(&sets, name, &mut Vec::new(), &mut acyclic)?;
    }

    Ok(Resolver {
        name: document.name,
        description: document.description,
        sets,
        modifiers,
        order,
        text: text.to_owned(),
    })
}

impl Modifier {
    /// Check that a modifier has at least two contexts, and that its default is
    /// one of them.
    fn check(&self, at: &str) -> Result<(), Error> {
        if self.contexts.len() < 2 {
            return Err(Error::new(at, "needs at least two contexts"));
        }

        if let Some(default) = &self.default
            && !self.contexts.iter().any(|(context, _)| context == default)
        {
            return Err(Error::new(
                at,
                format!("has default {default}, which is not one of its contexts"),
            ));
        }

        Ok(())
    }
}

impl Step {
    /// The name of the set or modifier.
    fn name(&self) -> &str {
        match self {
            Self::Set { name, .. } | Self::Modifier { name, .. } => name,
        }
    }
}

/// Whether two items of the resolution order have the same name, which is not
/// allowed. The exception is a set in `sets` and a modifier in `modifiers`,
/// which the specification lets share a name.
fn repeats(seen: &Step, seen_inline: bool, step: &Step, inline: bool) -> bool {
    let same_kind = matches!(
        (seen, step),
        (Step::Set { .. }, Step::Set { .. }) | (Step::Modifier { .. }, Step::Modifier { .. })
    );

    seen.name() == step.name() && (same_kind || seen_inline || inline)
}

/// A place, from its keys and indices.
fn keys(segments: &[&str]) -> Vec<String> {
    segments.iter().map(|&segment| segment.to_owned()).collect()
}

/// A place inside another.
fn within(written: &[String], segments: &[&str]) -> Vec<String> {
    [written, &keys(segments)].concat()
}

/// Report sets that include each other in a cycle, starting from `name`.
/// `stack` has the sets being followed. `acyclic` has those already checked, so
/// that each is followed once.
fn check_cycles(
    sets: &BTreeMap<String, Vec<Source>>,
    name: &str,
    stack: &mut Vec<String>,
    acyclic: &mut BTreeSet<String>,
) -> Result<(), Error> {
    if acyclic.contains(name) {
        return Ok(());
    }

    if let Some(start) = stack.iter().position(|seen| seen == name) {
        let chain = [&stack[start..], &[name.to_owned()]].concat().join(" -> ");

        return Err(Error::new(
            &format!("sets.{}", stack[start]),
            format!("sets form a cycle: {chain}"),
        ));
    }

    stack.push(name.to_owned());

    for source in &sets[name] {
        if let Source::Set(next) = source {
            check_cycles(sets, next, stack, acyclic)?;
        }
    }

    stack.pop();
    acyclic.insert(name.to_owned());

    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use crate::test_support::resolver_problems;

    /// A resolver document with one empty set in its resolution order, and the
    /// members of `extra`.
    fn with(extra: &Json) -> Json {
        let mut document = json!({
            "version": "2025.10",
            "resolutionOrder": [{ "type": "set", "name": "tokens", "sources": [] }],
        });

        if let (Some(document), Some(extra)) = (document.as_object_mut(), extra.as_object()) {
            document.extend(extra.clone());
        }

        document
    }

    #[test]
    fn requires_a_set_or_modifier_in_the_resolution_order() {
        let empty = with(&json!({ "resolutionOrder": [] }));

        assert_eq!(
            resolver_problems(&empty),
            ["resolutionOrder: must list at least one set or modifier"]
        );
    }

    #[test]
    fn requires_version_2025_10() {
        let old = with(&json!({ "version": "2024" }));

        assert_eq!(
            resolver_problems(&old),
            ["version: must be \"2025.10\", not \"2024\""]
        );
    }

    #[test]
    fn requires_a_choice_of_contexts_and_a_default_among_them() {
        let one = with(&json!({
            "modifiers": { "theme": { "contexts": { "light": [] } } },
        }));

        let stray_default = with(&json!({
            "modifiers": { "theme": { "contexts": { "light": [], "dark": [] }, "default": "dim" } },
        }));

        assert_eq!(
            resolver_problems(&one),
            ["modifiers.theme: needs at least two contexts"]
        );

        assert_eq!(
            resolver_problems(&stray_default),
            ["modifiers.theme: has default dim, which is not one of its contexts"]
        );
    }

    #[test]
    fn rejects_references_the_specification_forbids() {
        let to_modifier = with(&json!({
            "modifiers": { "theme": { "contexts": { "light": [], "dark": [] } } },
            "sets": { "a": { "sources": [{ "$ref": "#/modifiers/theme" }] } },
        }));

        let into_order = with(&json!({
            "sets": { "a": { "sources": [{ "$ref": "#/resolutionOrder/0" }] } },
        }));

        let whole_document = with(&json!({
            "sets": { "a": { "sources": [{ "$ref": "#" }] } },
        }));

        assert_eq!(
            resolver_problems(&to_modifier),
            ["sets.a.sources[0]: refers to #/modifiers/theme; a source cannot refer to a modifier"]
        );

        assert_eq!(
            resolver_problems(&into_order),
            [
                "sets.a.sources[0]: refers to #/resolutionOrder/0; nothing may refer into the \
                 resolution order"
            ]
        );

        assert_eq!(
            resolver_problems(&whole_document),
            ["sets.a.sources[0]: refers to #, the whole resolver document, which is not a source"]
        );
    }

    #[test]
    fn rejects_text_that_is_not_json() {
        let position = |text: &str| {
            let error = super::read(text).expect_err("is not JSON");

            error.problems()[0]
                .position()
                .map(|at| (at.line, at.column))
        };

        // A key that ends in the middle of an escape, and very deep nesting.
        assert_eq!(position("{\"a\\"), Some((1, 4)));
        assert_eq!(position(&"[".repeat(200_000)), Some((1, 128)));
    }

    #[test]
    fn places_problems_in_names_with_dots() {
        let text = r##"{
  "version": "2025.10",
  "sets": {
    "brand": { "sources": [] },
    "brand.v2": { "sources": [3] }
  },
  "modifiers": {
    "size": { "contexts": {
      "v1": [],
      "v1.5": [{ "$ref": "#/$defs/a~2" }]
    } }
  },
  "resolutionOrder": [{ "$ref": "#/sets/brand" }]
}"##;

        let error = super::read(text).expect_err("two bad sources");

        assert_eq!(
            error.to_string(),
            "5:31: sets.brand.v2.sources[0]: must be an object: tokens, or a $ref\n\
             10:16: modifiers.size.contexts.v1.5[0]: #/$defs/a~2 is not a JSON Pointer: ~ must be \
             followed by 0 or 1"
        );
    }

    #[test]
    fn rejects_undefined_sets_and_pointer_cycles() {
        let undefined = with(&json!({ "resolutionOrder": [{ "$ref": "#/sets/gone" }] }));

        let cycle = with(&json!({
            "$defs": { "x": { "$ref": "#/$defs/y" }, "y": { "$ref": "#/$defs/x" } },
            "sets": { "a": { "sources": [{ "$ref": "#/$defs/x" }] } },
        }));

        assert_eq!(
            resolver_problems(&undefined),
            ["resolutionOrder[0]: refers to #/sets/gone, which is not defined"]
        );

        assert_eq!(
            resolver_problems(&cycle),
            [
                "sets.a.sources[0]: references form a cycle: #/$defs/x -> #/$defs/y -> \
                 #/$defs/x"
            ]
        );
    }

    #[test]
    fn rejects_repeated_names_in_the_resolution_order() {
        let repeated = with(&json!({ "resolutionOrder": [
            { "type": "set", "name": "a", "sources": [] },
            { "type": "set", "name": "a", "sources": [] },
        ] }));

        let theme = json!({ "contexts": { "light": [], "dark": [] }, "default": "light" });

        let shared = with(&json!({
            "sets": { "theme": { "sources": [] } },
            "modifiers": { "theme": theme },
            "resolutionOrder": [
                { "$ref": "#/sets/theme" },
                { "$ref": "#/modifiers/theme" },
            ],
        }));

        let inline = with(&json!({
            "modifiers": { "theme": theme },
            "resolutionOrder": [
                { "$ref": "#/modifiers/theme" },
                { "type": "set", "name": "theme", "sources": [] },
            ],
        }));

        assert_eq!(
            resolver_problems(&repeated),
            ["resolutionOrder[1]: repeats the name a"]
        );

        // A set and a modifier can share a name, unless one is written in the
        // resolution order.
        assert!(super::read(&shared.to_string()).is_ok());

        assert_eq!(
            resolver_problems(&inline),
            ["resolutionOrder[1]: repeats the name theme"]
        );
    }

    #[test]
    fn reports_every_invalid_set_modifier_and_step() {
        let invalid = with(&json!({
            "sets": { "a": { "sources": [{ "$ref": "#/sets/gone" }] } },
            "modifiers": { "theme": { "contexts": { "light": [] } } },
            "resolutionOrder": [{ "$ref": "#/elsewhere" }],
        }));

        assert_eq!(
            resolver_problems(&invalid),
            [
                "sets.a.sources[0]: refers to #/sets/gone, which is not defined",
                "modifiers.theme: needs at least two contexts",
                "resolutionOrder[0]: refers to #/elsewhere; the resolution order may refer only \
                 to #/sets/<name> and #/modifiers/<name>",
            ]
        );
    }

    #[test]
    fn requires_extensions_to_be_an_object() {
        let invalid = with(&json!({
            "sets": { "a": { "sources": [], "$extensions": 3 } },
            "modifiers": {
                "m": { "contexts": { "x": [], "y": [] }, "$extensions": [] },
            },
        }));

        assert_eq!(
            resolver_problems(&invalid),
            [
                "sets.a: $extensions must be an object",
                "modifiers.m: $extensions must be an object",
            ]
        );
    }

    #[test]
    fn reports_an_invalid_set_once() {
        let invalid = with(&json!({
            "sets": { "a/b": {} },
            "resolutionOrder": [
                { "$ref": "#/sets/a~1b" },
                { "$ref": "#/sets/a~1b", "description": "again" },
            ],
        }));

        // The second item changes the set, so it has its own problem.
        assert_eq!(
            resolver_problems(&invalid),
            [
                "sets.a/b: missing field `sources`",
                "resolutionOrder[1]: missing field `sources`",
            ]
        );
    }
}
