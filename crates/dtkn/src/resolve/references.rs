//! Follow the references in a document, resolving each token once.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Map, Value as Json};

use super::parts::{part_references, pointer_references};
use super::place::{Place, descend, locate, whole};
use crate::budget::{Budget, Size};
use crate::error::{Code, Error, Result};
use crate::path::child;
use crate::pointer::pointer;
use crate::tree::{Group, Member, Token};
use crate::upgrade;
use crate::value::{self, Type, parts};
use crate::walk::{Draft, Entry, Index, Written};

/// The most tokens that can refer to each other in a row. A real design system
/// has a few. Without a limit, a very long chain would overflow the stack.
const MAX_CHAIN: usize = 100;

/// Resolve every token in a document.
pub fn resolve(root: &Draft, budget: &mut Budget) -> Result<Group> {
    let mut references = References {
        index: Index::new(root),
        stack: Vec::new(),
        resolved: HashMap::new(),
        valid: HashSet::new(),
        budget,
    };

    references.group(root, "")
}

/// Follows references. Keeps the tokens it is in the middle of, to find cycles.
struct References<'a> {
    /// Every group and token by path.
    index: Index<'a>,

    /// The paths of the tokens being resolved, from the first to the current
    /// one. Used to find cycles.
    stack: Vec<String>,

    /// The type and value of each token already resolved. Without this, a chain
    /// of tokens that each refer to the one before in several parts would take
    /// exponential time.
    resolved: HashMap<String, (Type, Rc<Json>)>,

    /// The paths of the tokens whose values are known to be valid.
    valid: HashSet<String>,

    /// How much more can be copied.
    budget: &'a mut Budget,
}

impl References<'_> {
    /// Resolve every token in the group `draft`. Its path is `path`.
    fn group(&mut self, draft: &Draft, path: &str) -> Result<Group> {
        let mut members = Vec::new();
        let mut problems = Vec::new();

        for (name, entry) in &draft.members {
            let path = child(path, name);

            let member = match entry {
                Entry::Group(inner) => self.group(inner, &path).map(Member::Group),
                Entry::Token(written) => self.member(written, &path).map(Member::Token),
            };

            match member {
                Ok(member) => members.push((name.clone(), member)),
                Err(error) => problems.push(error),
            }

            // Every reference after this would fail too.
            if self.budget.is_spent() {
                break;
            }
        }

        if !problems.is_empty() {
            return Err(Error::combine(problems));
        }

        Ok(Group {
            kind: draft.kind,
            description: draft.description.clone(),
            deprecated: draft.deprecated.clone(),
            extensions: draft.extensions.clone(),
            extends: draft.extends.clone(),
            members,
        })
    }

    /// Resolve and read one token.
    ///
    /// If its whole value is a reference, an invalid value is reported at the
    /// token that has the value, not at this one.
    fn member(&mut self, written: &Written, path: &str) -> Result<Token> {
        let (kind, value) = self.token(path, path)?;
        let alias = self.alias(&written.value, path)?;

        // Until here, the two tokens share the value.
        if alias.is_some() {
            self.count(&value, path)
                .map_err(|error| error.inside(path, "$value"))?;
        }

        let value =
            value::decode(kind, &value).map_err(|error| self.invalid(path, kind, &value, error))?;

        // If the whole value is a reference, there are no separate parts.
        let (parts, pointers) = if alias.is_some() {
            (Vec::new(), Vec::new())
        } else {
            let parts = part_references(&self.index, kind, &written.value);
            let pointers = pointer_references(&self.index, &written.value, &parts);

            (parts, pointers)
        };

        Ok(Token {
            description: written.description.clone(),
            deprecated: written.deprecated.clone(),
            extensions: written.extensions.clone(),
            reference: alias,
            parts,
            pointers,
            value,
        })
    }

    /// The type and value of the token at `path`, with every reference
    /// replaced. `from` is the token that refers to it.
    fn token(&mut self, path: &str, from: &str) -> Result<(Type, Rc<Json>)> {
        let Some(written) = self.index.token(path) else {
            return Err(Error::new(
                from,
                format!("refers to {path}, which is not a token"),
            ));
        };

        if let Some(resolved) = self.resolved.get(path) {
            return Ok(resolved.clone());
        }

        if let Some(start) = self.stack.iter().position(|seen| seen == path) {
            let chain = [&self.stack[start..], &[path.to_owned()]]
                .concat()
                .join(" -> ");

            return Err(Error::new(
                from,
                format!("references form a cycle: {chain}"),
            ));
        }

        if self.stack.len() >= MAX_CHAIN {
            return Err(Error::new(
                from,
                format!("is in a chain of more than {MAX_CHAIN} tokens"),
            ));
        }

        self.stack.push(path.to_owned());
        let resolved = self.written(written, path);
        self.stack.pop();

        // Errors are not kept, because a cycle is reported from where it is
        // found.
        if let Ok(resolved) = &resolved {
            self.resolved.insert(path.to_owned(), resolved.clone());
        }

        resolved
    }

    /// The type and value of the token `written`, which is at `path`.
    fn written(&mut self, written: &Written, path: &str) -> Result<(Type, Rc<Json>)> {
        let in_value = |error: Error| error.inside(path, "$value");

        if let Some(target) = self.alias(&written.value, path).map_err(in_value)? {
            let (kind, value) = self.token(&target, path).map_err(in_value)?;

            if let Some(own) = written.kind
                && own != kind
            {
                return Err(Error::new(
                    path,
                    format!("has $type {own} but refers to a {kind} token"),
                )
                .at(&["$type"]));
            }

            return Ok((kind, value));
        }

        let Some(kind) = written.kind.or(written.inherited) else {
            return Err(Error::new(
                path,
                "has no $type, and no group above it sets one",
            ));
        };

        let value = self
            .substitute(kind, &written.value, path)
            .map_err(in_value)?;

        Ok((kind, Rc::new(value)))
    }

    /// Resolve one part of a value. It must have the type `kind`.
    fn part(&mut self, kind: Type, value: &Json, path: &str) -> Result<Json> {
        let Some(target) = self.alias(value, path)? else {
            return self.substitute(kind, value, path);
        };

        let (found, value) = self.token(&target, path)?;

        if found != kind {
            return Err(Error::new(
                path,
                format!("refers to {target}, a {found} token, where a {kind} is expected"),
            ));
        }

        self.check(&target, kind, &value)?;
        self.count(&value, path)?;

        Ok(Json::clone(&value))
    }

    /// Count a value that the token at `path` is about to copy, and fail if the
    /// document has copied too much.
    fn count(&mut self, value: &Json, path: &str) -> Result<()> {
        self.budget
            .copy(Size::of(value))
            .map_err(|limit| Error::new(path, format!("$extends and references copy {limit}")))
    }

    /// Check the value of the token at `path` before it is copied into another.
    /// Without this, a chain of tokens that each copy an invalid value twice
    /// would double in size at every step.
    ///
    /// This gives the same problem as the token itself does, so it is listed
    /// once.
    fn check(&mut self, path: &str, kind: Type, value: &Json) -> Result<()> {
        if !self.valid.contains(path) {
            value::decode(kind, value).map_err(|error| self.invalid(path, kind, value, error))?;
            self.valid.insert(path.to_owned());
        }

        Ok(())
    }

    /// The problem with a value that is not valid. It is reported at the token
    /// that has the value, which is the last in the chain of references from
    /// `path`. If the value is from a draft before 2025.10, the message says
    /// so.
    fn invalid(&self, path: &str, kind: Type, value: &Json, message: String) -> Error {
        let origin = self.origin(path);

        // Mention the string that the message is about, and point to it.
        let found = upgrade::value(kind, value).and_then(|(_, found)| {
            found
                .into_iter()
                .find(|found| message.contains(&format!("\"{}\"", found.written)))
        });

        let Some(found) = found else {
            return Error::new(&origin, message).at(&["$value"]);
        };

        let mut at = vec!["$value"];
        at.extend(found.within.iter().map(String::as_str));

        Error::new(
            &origin,
            format!(
                "{message}; \"{}\" is from a draft before 2025.10; upgrading converts it if \
                 the token, or a group around it, has a $type",
                found.written
            ),
        )
        .at(&at)
        .coded(Code::EarlierDraft)
    }

    /// The last token in the chain of references from `path`, which has the
    /// value. `token` has already checked that there is no cycle.
    fn origin(&self, path: &str) -> String {
        let mut origin = path.to_owned();

        let next = |origin: &str| {
            let written = self.index.token(origin)?;

            whole(&self.index, &written.value).ok().flatten()
        };

        while let Some(target) = next(&origin) {
            origin = target;
        }

        origin
    }

    /// Replace the references inside a value of type `kind`. First come those
    /// that stand for a part the specification lists, which must have the
    /// part's type. Then come other JSON Pointers.
    fn substitute(&mut self, kind: Type, value: &Json, path: &str) -> Result<Json> {
        let mut value = self.parts(kind, value, path)?;
        self.pointers(&mut value, path)?;

        Ok(value)
    }

    /// Replace the references that stand for the parts of a value.
    fn parts(&mut self, kind: Type, value: &Json, path: &str) -> Result<Json> {
        match value {
            Json::Array(items) if matches!(kind, Type::Shadow | Type::Gradient) => {
                self.layers(kind, items, path)
            }
            Json::Object(object) if kind == Type::StrokeStyle => {
                let mut object = object.clone();

                if let Some(Json::Array(lengths)) = object.get("dashArray").cloned() {
                    let lengths = lengths
                        .iter()
                        .enumerate()
                        .map(|(index, length)| {
                            self.part(Type::Dimension, length, path).map_err(|error| {
                                error
                                    .inside(path, &index.to_string())
                                    .inside(path, "dashArray")
                            })
                        })
                        .collect::<Result<_>>()?;

                    object.insert("dashArray".to_owned(), Json::Array(lengths));
                }

                Ok(Json::Object(object))
            }
            Json::Object(object) => Ok(Json::Object(self.fields(kind, object, path)?)),
            _ => Ok(value.clone()),
        }
    }

    /// Replace the references in the parts of an object.
    fn fields(
        &mut self,
        kind: Type,
        object: &Map<String, Json>,
        path: &str,
    ) -> Result<Map<String, Json>> {
        let mut object = object.clone();

        for &(name, part) in parts(kind) {
            if let Some(value) = object.get(name) {
                let value = self
                    .part(part, value, path)
                    .map_err(|error| error.inside(path, name))?;
                object.insert(name.to_owned(), value);
            }
        }

        Ok(object)
    }

    /// Resolve a list of shadows or gradient stops. A reference to a token of
    /// the same type stands for one item.
    fn layers(&mut self, kind: Type, items: &[Json], path: &str) -> Result<Json> {
        let mut layers = Vec::new();

        for (index, item) in items.iter().enumerate() {
            self.layer(kind, item, path, &mut layers)
                .map_err(|error| error.inside(path, &index.to_string()))?;
        }

        Ok(Json::Array(layers))
    }

    /// Resolve one shadow or gradient stop, and add it to `layers`.
    fn layer(&mut self, kind: Type, item: &Json, path: &str, layers: &mut Vec<Json>) -> Result<()> {
        match (self.alias(item, path)?, item) {
            (Some(target), _) => match self.part(kind, item, path)? {
                Json::Array(mut inner) if inner.len() == 1 => layers.append(&mut inner),
                Json::Array(inner) => {
                    return Err(Error::new(
                        path,
                        format!(
                            "refers to {target}, which holds {} items; a reference in a \
                             list stands for one item, and lists are not flattened",
                            inner.len()
                        ),
                    ));
                }
                layer => layers.push(layer),
            },
            (None, Json::Object(object)) => {
                layers.push(Json::Object(self.fields(kind, object, path)?));
            }
            (None, _) => layers.push(item.clone()),
        }

        Ok(())
    }

    /// The token that a value refers to, if the whole value is a reference.
    fn alias(&self, value: &Json, path: &str) -> Result<Option<String>> {
        whole(&self.index, value).map_err(|message| Error::new(path, message))
    }

    /// Replace every JSON Pointer in a value with what it points to.
    fn pointers(&mut self, value: &mut Json, path: &str) -> Result<()> {
        match value {
            Json::Object(object) if object.contains_key("$ref") => {
                let Some(target) = pointer(value) else {
                    return Err(Error::new(
                        path,
                        "a $ref must be a string, with no other keys beside it",
                    ));
                };

                *value = self.pointed(target, path)?;
            }
            Json::Object(object) => {
                for (key, item) in object {
                    self.pointers(item, path)
                        .map_err(|error| error.inside(path, key))?;
                }
            }
            Json::Array(items) => {
                for (index, item) in items.iter_mut().enumerate() {
                    self.pointers(item, path)
                        .map_err(|error| error.inside(path, &index.to_string()))?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    /// The value that a JSON Pointer leads to, with every reference replaced.
    fn pointed(&mut self, pointer: &str, from: &str) -> Result<Json> {
        let place = locate(&self.index, pointer).map_err(|message| Error::new(from, message))?;

        let (token, property, rest) = match place {
            Place::Token(token) => (token, "$value".to_owned(), Vec::new()),
            Place::Inside { token, property, rest } => (token, property, rest),
        };

        let mut copied = None;

        let value = match property.as_str() {
            "$value" => {
                let (kind, value) = self.token(&token, from)?;
                copied = Some(kind);

                value
            }
            "$type" => Rc::new(Json::from(self.token(&token, from)?.0.name())),
            "$description" => {
                let written = self.index.token(&token);
                let description = written.and_then(|written| written.description.clone());

                Rc::new(Json::from(description))
            }
            _ => {
                return Err(Error::new(
                    from,
                    format!(
                        "refers to {pointer}; a pointer into a token may name only its $value, $type, or $description"
                    ),
                ));
            }
        };

        let found = descend(&value, &rest)
            .filter(|found| !found.is_null())
            .ok_or_else(|| {
                Error::new(from, format!("refers to {pointer}, which does not exist"))
            })?;

        if let Some(kind) = copied {
            self.check(&token, kind, &value)?;
        }

        self.count(found, from)?;

        Ok(found.clone())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::MAX_CHAIN;
    use crate::budget::Budget;
    use crate::test_support::{black, document, number, problems, px, value};
    use crate::value::{
        Border, Color, ColorSpace, Component, Dimension, DimensionUnit, StrokeName, StrokeStyle,
        Type, Value,
    };

    fn pixels(value: f64) -> Dimension {
        Dimension { value, unit: DimensionUnit::Px }
    }

    fn srgb(red: f64, green: f64, blue: f64) -> Color {
        Color {
            space: ColorSpace::Srgb,
            components: [red, green, blue].map(Component::Number),
            alpha: 1.0,
            hex: None,
        }
    }

    /// A shadow whose color refers to `ink` and whose vertical offset refers to
    /// `hair`.
    fn layer() -> serde_json::Value {
        json!({
            "color": "{ink}", "offsetX": px(0.0), "offsetY": "{hair}",
            "blur": px(2.0), "spread": px(0.0),
        })
    }

    #[test]
    fn types_come_from_the_token_its_reference_or_its_group() {
        let parsed = document(&json!({
            "base": { "$type": "color", "black": { "$value": black() } },
            "role": {
                "$type": "dimension",
                "ink": { "$value": "{base.black}" },
                "count": number(3.0),
            },
        }));

        let kind = |path| parsed.token(path).map(crate::Token::kind);

        assert_eq!(kind("base.black"), Some(Type::Color));
        assert_eq!(kind("role.ink"), Some(Type::Color));
        assert_eq!(kind("role.count"), Some(Type::Number));
    }

    #[test]
    fn replaces_references_inside_composite_values() {
        let parsed = document(&json!({
            "ink": { "$type": "color", "$value": black() },
            "hair": { "$type": "dimension", "$value": px(0.5) },
            "rule": {
                "$type": "border",
                "$value": { "color": "{ink}", "width": "{hair}", "style": "dashed" },
            },
        }));

        let rule = parsed.token("rule").expect("rule is a token");

        let expected = Border {
            color: srgb(0.0, 0.0, 0.0),
            width: pixels(0.5),
            style: StrokeStyle::Named(StrokeName::Dashed),
        };

        assert_eq!(rule.value, Value::Border(expected));
        assert_eq!(rule.reference, None);
    }

    #[test]
    fn reports_an_invalid_part_once_where_it_is_written() {
        let invalid = json!({
            "ink": { "$type": "color", "$value": { "colorSpace": "srgb", "components": [2, 0, 0] } },
            "alias": { "$value": "{ink}" },
            "rule": {
                "$type": "border",
                "$value": { "color": "{alias}", "width": px(1.0), "style": "solid" },
            },
        });

        let found = problems(&invalid);

        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("ink: "), "{found:?}");
    }

    #[test]
    fn reads_a_reference_in_a_list_as_one_item() {
        let parsed = document(&json!({
            "ink": { "$type": "color", "$value": black() },
            "hair": { "$type": "dimension", "$value": px(0.5) },
            "low": { "$type": "shadow", "$value": layer() },
            "stack": { "$type": "shadow", "$value": ["{low}", layer()] },
        }));

        let Value::Shadow(stack) = value(&parsed, "stack") else {
            panic!("stack is not a shadow");
        };

        assert_eq!(stack.0.len(), 2);
        assert_eq!(stack.0[0], stack.0[1]);
    }

    #[test]
    fn follows_long_chains_but_not_endless_ones() {
        // Each token refers to the next, so the first follows all the others.
        // The deepest are the ones through a part of a value.
        let chain = |tokens: usize, link: fn(usize) -> Json, end: Json| {
            let mut document = json!({});

            for index in 1..tokens {
                document[format!("t{index}")] = link(index + 1);
            }

            document[format!("t{tokens}")] = end;

            document
        };

        let whole = |next| json!({ "$value": format!("{{t{next}}}") });
        let layer = |next| json!({ "$type": "shadow", "$value": [format!("{{t{next}}}")] });

        let inside = |next| {
            json!({
                "$type": "cubicBezier",
                "$value": [0, { "$ref": format!("#/t{next}/$value/1") }, 1, 1],
            })
        };

        let shadow = json!({
            "$type": "shadow",
            "$value": {
                "color": black(), "offsetX": px(0.0), "offsetY": px(0.0),
                "blur": px(0.0), "spread": px(0.0),
            },
        });

        let curve = json!({ "$type": "cubicBezier", "$value": [0, 0, 1, 1] });

        for (link, end) in [
            (whole as fn(usize) -> Json, number(1.0)),
            (layer, shadow),
            (inside, curve),
        ] {
            let read = document(&chain(MAX_CHAIN, link, end.clone()));
            assert_eq!(read.tokens().len(), MAX_CHAIN);

            let found = problems(&chain(MAX_CHAIN + 1, link, end));
            assert_eq!(found.len(), 1, "{found:?}");

            assert!(
                found[0].ends_with("is in a chain of more than 100 tokens"),
                "{found:?}"
            );
        }
    }

    #[test]
    fn rejects_a_reference_in_a_list_to_several_items() {
        let stacked = json!({
            "ink": { "$type": "color", "$value": black() },
            "hair": { "$type": "dimension", "$value": px(0.5) },
            "pair": { "$type": "shadow", "$value": [layer(), layer()] },
            "stack": { "$type": "shadow", "$value": ["{pair}"] },
        });

        assert_eq!(
            problems(&stacked),
            [
                "stack: refers to pair, which holds 2 items; a reference in a list stands for \
                 one item, and lists are not flattened"
            ]
        );
    }

    #[test]
    fn rejects_missing_untyped_and_mistyped_references() {
        let missing = json!({ "a": { "$type": "number", "$value": "{b}" } });
        let untyped = json!({ "a": { "$value": 1 } });
        let mistyped = json!({ "a": number(1.0), "b": { "$type": "dimension", "$value": "{a}" } });

        let part = json!({
            "a": number(1.0),
            "b": {
                "$type": "border",
                "$value": { "color": "{a}", "width": px(1.0), "style": "solid" },
            },
        });

        assert_eq!(problems(&missing), ["a: refers to b, which is not a token"]);

        assert_eq!(
            problems(&untyped),
            ["a: has no $type, and no group above it sets one"]
        );

        assert_eq!(
            problems(&mistyped),
            ["b: has $type dimension but refers to a number token"]
        );

        assert_eq!(
            problems(&part),
            ["b: refers to a, a number token, where a color is expected"]
        );
    }

    #[test]
    fn reports_a_cycle_from_each_token_in_it() {
        let cycle = json!({
            "a": { "$type": "number", "$value": "{b}" },
            "b": { "$type": "number", "$value": "{a}" },
        });

        assert_eq!(
            problems(&cycle),
            [
                "b: references form a cycle: a -> b -> a",
                "a: references form a cycle: b -> a -> b",
            ]
        );
    }

    #[test]
    fn follows_json_pointers_to_token_values() {
        let parsed = document(&json!({
            "base": {
                "blue": { "$type": "color", "$value": black() },
                "a/b": number(2.0),
                "c d": number(3.0),
            },
            "primary": { "$ref": "#/base/blue/$value" },
            "escaped": { "$ref": "#/base/a~1b/$value" },
            "encoded": { "$ref": "#/base/c%20d/$value" },
        }));

        let primary = parsed.token("primary").expect("primary is a token");

        assert_eq!(primary.kind(), Type::Color);
        assert_eq!(primary.reference.as_deref(), Some("base.blue"));
        assert_eq!(value(&parsed, "escaped"), &Value::Number(2.0));
        assert_eq!(value(&parsed, "encoded"), &Value::Number(3.0));
    }

    #[test]
    fn follows_json_pointers_into_values() {
        let blue = json!({ "colorSpace": "srgb", "components": [0.25, 0.5, 0.75] });

        let parsed = document(&json!({
            "blue": { "$type": "color", "$value": blue },
            "space": { "$type": "dimension", "$value": px(16.0) },
            "hue": { "$type": "number", "$ref": "#/blue/$value/components/2" },
            "tint": {
                "$type": "color",
                "$value": {
                    "colorSpace": "srgb",
                    "components": [{ "$ref": "#/blue/$value/components/0" }, 0.5, 1],
                },
            },
            "gap": {
                "$type": "dimension",
                "$value": { "value": 2, "unit": { "$ref": "#/space/$value/unit" } },
            },
        }));

        assert_eq!(value(&parsed, "hue"), &Value::Number(0.75));
        assert_eq!(value(&parsed, "tint"), &Value::Color(srgb(0.25, 0.5, 1.0)));
        assert_eq!(value(&parsed, "gap"), &Value::Dimension(pixels(2.0)));
    }

    #[test]
    fn rejects_pointers_that_lead_nowhere() {
        let missing = json!({ "a": { "$ref": "#/b/$value" } });
        let token = json!({ "a": { "$ref": "#/b" }, "b": number(1.0) });

        let group = json!({
            "a": { "$type": "number", "$value": { "$ref": "#/g" } },
            "g": { "n": number(1.0) },
        });

        let property = json!({
            "a": { "$type": "number", "$value": { "$ref": "#/g/$description" } },
            "g": { "$description": "Gaps", "n": number(1.0) },
        });

        let other_file = json!({ "a": { "$ref": "other.json#/a" } });
        let dotted = json!({ "a": { "b": number(1.0) }, "c": { "$ref": "#/a.b" } });
        let escape = json!({ "a": { "$ref": "#/a~2b" } });

        assert_eq!(
            problems(&missing),
            ["a: refers to #/b/$value, which does not exist"]
        );

        assert_eq!(
            problems(&token),
            ["a: refers to #/b, which is a token, not a value; refer to its value as #/b/$value"]
        );

        assert_eq!(
            problems(&group),
            ["a: refers to #/g, which is a group, not a token or a value"]
        );

        assert_eq!(
            problems(&property),
            ["a: refers to #/g/$description, but a reference cannot go to a property of a group"]
        );

        assert_eq!(
            problems(&other_file),
            [
                "a: other.json#/a refers to another document; only pointers into this one, \
                 starting with #, are supported"
            ]
        );

        assert_eq!(
            problems(&dotted),
            ["c: refers to #/a.b, which does not exist"]
        );

        assert_eq!(
            problems(&escape),
            ["a: #/a~2b is not a JSON Pointer: ~ must be followed by 0 or 1"]
        );
    }

    #[test]
    fn rejects_pointers_that_cycle_lack_a_type_or_have_company() {
        let cycle = json!({ "a": { "$type": "number", "$ref": "#/a/$value" } });
        let untyped = json!({ "a": number(1.0), "b": { "$ref": "#/a/$type" } });

        let beside = json!({
            "a": number(1.0),
            "b": {
                "$type": "dimension",
                "$value": { "value": { "$ref": "#/a", "x": 1 }, "unit": "px" },
            },
        });

        assert_eq!(problems(&cycle), ["a: references form a cycle: a -> a"]);

        assert_eq!(
            problems(&untyped),
            ["b: has no $type, and no group above it sets one"]
        );

        assert_eq!(
            problems(&beside),
            ["b: a $ref must be a string, with no other keys beside it"]
        );
    }

    /// The parts of each token point to the token before it. If each pointer
    /// were followed again every time, this would take exponential time.
    #[test]
    fn reports_a_missing_place_in_an_invalid_value() {
        let document = json!({
            "bad": { "$type": "dimension", "$value": { "value": 1, "unit": "em" } },
            "other": { "$type": "number", "$value": { "$ref": "#/bad/$value/typo" } },
        });

        assert_eq!(
            problems(&document),
            [
                "bad: unknown variant `em`, expected `px` or `rem`",
                "other: refers to #/bad/$value/typo, which does not exist",
            ]
        );
    }

    #[test]
    fn counts_every_way_to_copy_a_value() {
        // A size is 3 values.
        let referring = [
            json!({ "$type": "dimension", "$value": "{a}" }),
            json!({ "$type": "dimension", "$value": { "$ref": "#/a/$value" } }),
            json!({ "$type": "strokeStyle", "$value": { "dashArray": ["{a}"], "lineCap": "butt" } }),
            json!({
                "$type": "dimension",
                "$value": { "value": { "$ref": "#/a/$value/value" }, "unit": "px" },
            }),
        ];

        for (value, copied) in referring.into_iter().zip([3, 3, 3, 1]) {
            let document = json!({
                "a": { "$type": "dimension", "$value": px(1.0) },
                "b": value,
                "c": value,
            });

            let read = |values| {
                let document = document.as_object().expect("the document is an object");
                let draft = crate::walk::walk(document).expect("the document has tokens");

                super::resolve(&draft, &mut Budget::new(values, usize::MAX))
                    .map_err(|error| error.to_string())
            };

            assert!(read(copied * 2).is_ok(), "{value}");

            assert_eq!(
                read(copied * 2 - 1),
                Err(format!(
                    "c: $extends and references copy more than {} values",
                    copied * 2 - 1
                ))
            );

            // Only the first one over the limit is reported.
            assert_eq!(
                read(0),
                Err("b: $extends and references copy more than 0 values".to_owned())
            );
        }
    }

    /// Each token would hold the one before twice, so the last would have 2^40
    /// values.
    #[test]
    fn stops_at_an_invalid_value_before_copying_it() {
        let mut document = json!({ "t0": { "$type": "number", "$value": { "a": 1, "b": 1 } } });

        for index in 1..=40 {
            let before = json!({ "$ref": format!("#/t{}/$value", index - 1) });

            document[format!("t{index}")] =
                json!({ "$type": "number", "$value": { "a": before, "b": before } });
        }

        assert_eq!(
            problems(&document),
            ["t0: invalid type: map, expected a number"]
        );
    }

    #[test]
    fn resolves_each_token_once() {
        let mut chain = serde_json::Map::new();

        chain.insert(
            "rule0".to_owned(),
            json!({ "$type": "border", "$value": { "color": black(), "width": px(1.0), "style": "solid" } }),
        );

        for index in 1..64 {
            let part = |name: &str| json!({ "$ref": format!("#/rule{}/$value/{name}", index - 1) });

            let rule = json!({
                "$type": "border",
                "$value": { "color": part("color"), "width": part("width"), "style": part("style") },
            });

            chain.insert(format!("rule{index}"), rule);
        }

        let parsed = document(&serde_json::Value::Object(chain));

        assert_eq!(value(&parsed, "rule63"), value(&parsed, "rule0"));
    }
}
