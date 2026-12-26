//! Expand `$extends`, before the rest of the document is read.
//!
//! A group that extends another starts as a copy of it, including properties
//! such as `$type` and `$description`. The group's own members are then merged
//! on top. A nested group is merged with the copied group of the same name. A
//! token or property replaces the copied one completely.
//!
//! A group can also use `"$ref": "#/base/group"` with members of its own beside
//! it. The specification treats this the same as `$extends`. A `$ref` with no
//! members beside it is a token, such as `{ "$ref": "#/base/size/$value" }`.
//!
//! What is copied is the other group with everything that it inherits, either
//! through its own `$extends` or through that of a group around it. For
//! example, if `card` extends `panel`, then `card.header` also has the members
//! of `panel.header`. A group that extends `card.header` gets them too.
//!
//! To do this, each group is seen as a list of **layers**: the groups in the
//! document that it is made of. The bottom layer comes first, and the group
//! itself is on top. Finding the layers of a group doesn't expand anything
//! else, so a group can extend its neighbor even if the group around both of
//! them extends something.
//!
//! A group cannot extend itself, a group that contains it, or a group that
//! leads back to it.
//!
//! A few lines can describe a huge document. For example, if each group holds
//! two groups that extend the one before, every level doubles the size. To stop
//! this, expansion fails after copying [`MAX_MEMBERS`] members, or past
//! [`MAX_DEPTH`] levels. Both are far more than a real design system needs.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::{ptr, slice};

use serde_json::Value as Json;

use crate::error::{Error, Result};
use crate::json::{Object, is_group};
use crate::path::{child, reference};
use crate::pointer::{dotted, pointer};

/// The most members that `$extends` may copy. Tokens, groups, and their
/// properties all count.
pub const MAX_MEMBERS: usize = 1_000_000;

/// The most groups that can extend each other in a row, and the most groups
/// that can be inside each other once everything is copied.
const MAX_DEPTH: usize = 200;

/// Apply every `$extends` in the document. If it has none, there is nothing to
/// copy.
pub fn expand(root: &Object) -> Result<Cow<'_, Object>> {
    if extends_any(root) {
        expand_within(root, MAX_MEMBERS).map(Cow::Owned)
    } else {
        Ok(Cow::Borrowed(root))
    }
}

/// Whether a group, or any group inside it, extends another.
fn extends_any(group: &Object) -> bool {
    key(group).is_some()
        || group.iter().any(|(name, value)| match value {
            Json::Object(inner) => is_group(name, inner) && extends_any(inner),
            _ => false,
        })
}

/// Apply every `$extends` in the document, copying at most `limit` members.
fn expand_within(root: &Object, limit: usize) -> Result<Object> {
    let root = Layer { path: Rc::from(""), object: root, copied: false };

    let mut expander = Expander {
        root: root.clone(),
        following: Vec::new(),
        extended: HashMap::new(),
        checked: HashSet::new(),
        copied: 0,
        limit,
    };

    // Look for problems where each `$extends` is written, before copying
    // anything. This way each is found once, and not again in every copy.
    let mut problems = Vec::new();
    expander.follow_all(&root, &mut problems);

    if problems.is_empty() {
        expander.find_cycles(&root, &mut Vec::new(), &mut problems);
    }

    if !problems.is_empty() {
        return Err(Error::combine(problems));
    }

    expander.merge(vec![root], 0)
}

/// A group as it is written in the document.
#[derive(Clone)]
struct Layer<'a> {
    /// The path of the group.
    path: Rc<str>,

    /// The group.
    object: &'a Object,

    /// Whether `$extends` copies the group to another place. If not, it is used
    /// where it is written.
    copied: bool,
}

impl Layer<'_> {
    /// Whether both are the same group in the document. Paths can't tell,
    /// because a name with a dot in it, which is reported later, can give two
    /// groups the same path.
    fn is(&self, other: &Self) -> bool {
        ptr::eq(self.object, other.object)
    }
}

/// Expands groups. Keeps the groups it is in the middle of, to find cycles, and
/// counts what it copies, to stop at the limit.
struct Expander<'a> {
    /// The whole document, for finding the groups that `$extends` names.
    root: Layer<'a>,

    /// The groups whose `$extends` is being followed, from first to last. Used
    /// to find cycles.
    following: Vec<Layer<'a>>,

    /// What [`Self::extended`] found for each group, by the group's address.
    /// Each `$extends` is followed only once.
    extended: HashMap<*const Object, Result<Vec<Layer<'a>>>>,

    /// The addresses of the groups that [`Self::find_cycles`] has finished.
    checked: HashSet<*const Object>,

    /// How many members have been copied.
    copied: usize,

    /// How many members may be copied.
    limit: usize,
}

impl<'a> Expander<'a> {
    /// Follow the `$extends` of a group, and of every group written inside it.
    /// Adds what is wrong with them to `problems`.
    fn follow_all(&mut self, group: &Layer<'a>, problems: &mut Vec<Error>) {
        if let Err(error) = self.extended(group) {
            problems.push(error);
        }

        for inner in groups_in(group) {
            self.follow_all(&inner, problems);
        }
    }

    /// Find groups that would end up inside themselves. For example, `a.b`
    /// extends `c`, and `c.d` extends `a`. `within` has the groups that led to
    /// this one, each of which contains or extends the next.
    fn find_cycles(
        &mut self,
        group: &Layer<'a>,
        within: &mut Vec<Layer<'a>>,
        problems: &mut Vec<Error>,
    ) {
        if self.checked.contains(&ptr::from_ref(group.object)) {
            return;
        }

        if let Some(start) = within.iter().position(|seen| seen.is(group)) {
            let extending: Vec<Layer> = within[start..]
                .iter()
                .filter(|group| key(group.object).is_some())
                .cloned()
                .collect();

            problems.extend(cycle(&extending));
            return;
        }

        if within.len() > MAX_DEPTH {
            problems.push(too_deep(group));
            return;
        }

        within.push(group.clone());

        for other in self.extended(group).into_iter().flatten() {
            self.find_cycles(&other, within, problems);
        }

        for inner in groups_in(group) {
            self.find_cycles(&inner, within, problems);
        }

        within.pop();
        self.checked.insert(ptr::from_ref(group.object));
    }

    /// Write one group of the expanded document. `written` has the groups that
    /// are written for this place, from the bottom layer to the top. There is
    /// more than one if a group around it is copied and also has it. `depth` is
    /// how many groups it is inside.
    fn merge(&mut self, written: Vec<Layer<'a>>, depth: usize) -> Result<Object> {
        if depth > MAX_DEPTH
            && let Some(group) = written.last()
        {
            return Err(too_deep(group));
        }

        let extends = written
            .iter()
            .rev()
            .find_map(|group| extended(group.object, &group.path).ok().flatten());

        let layers = self.layers(written, None)?;
        let mut merged = Object::new();

        // The top layer that has a member decides what it is.
        let mut top: HashMap<&str, (&Layer, &Json)> = HashMap::new();

        for layer in &layers {
            for (name, value) in layer.object {
                top.insert(name, (layer, value));
            }
        }

        for name in layers.iter().flat_map(|layer| layer.object.keys()) {
            // Several layers can have the same member. It is written once.
            let Some((layer, value)) = top.remove(name.as_str()) else {
                continue;
            };

            if matches!(name.as_str(), "$extends" | "$ref") {
                continue;
            }

            if layer.copied {
                self.count(name, value)?;
            }

            let value = match value {
                Json::Object(inner) if is_group(name, inner) => {
                    Json::Object(self.merge(members(&layers, name), depth + 1)?)
                }
                value => value.clone(),
            };

            merged.insert(name.clone(), value);
        }

        // A group's `$ref` means `$extends`, so it is written as one.
        if let Some(target) = extends {
            merged.insert("$extends".to_owned(), Json::String(format!("{{{target}}}")));
        }

        Ok(merged)
    }

    /// All the layers of a group. These are the groups in `written`, each with
    /// the layers from its `$extends` below it. If one of them is `except`, its
    /// `$extends` is ignored.
    fn layers(
        &mut self,
        written: Vec<Layer<'a>>,
        except: Option<&Layer>,
    ) -> Result<Vec<Layer<'a>>> {
        let mut layers = Vec::new();

        for group in written {
            if !except.is_some_and(|except| except.is(&group)) {
                layers.extend(self.extended(&group)?);
            }

            layers.push(group);
        }

        Ok(distinct(layers))
    }

    /// The layers that a group gets from its `$extends`. Empty if it has none.
    fn extended(&mut self, group: &Layer<'a>) -> Result<Vec<Layer<'a>>> {
        let address = ptr::from_ref(group.object);

        if key(group.object).is_none() {
            return Ok(Vec::new());
        }

        if let Some(layers) = self.extended.get(&address) {
            return layers.clone();
        }

        let layers = self.follow(group);
        self.extended.insert(address, layers.clone());

        layers
    }

    /// Follow the `$extends` of a group, and find the layers of the group it
    /// names. Problems are reported at the `$extends`, or at the `$ref` that is
    /// used as one.
    fn follow(&mut self, group: &Layer<'a>) -> Result<Vec<Layer<'a>>> {
        let path = &*group.path;
        let at = |error: Error| error.inside(path, key(group.object).unwrap_or("$extends"));

        let Some(target) = extended(group.object, path).map_err(at)? else {
            return Ok(Vec::new());
        };

        if target == path || path.starts_with(&format!("{target}.")) {
            return Err(at(Error::new(
                path,
                format!("cannot extend {target}, which contains it"),
            )));
        }

        if let Some(start) = self.following.iter().position(|seen| seen.is(group))
            && let Some(error) = cycle(&self.following[start..])
        {
            return Err(error);
        }

        if self.following.len() >= MAX_DEPTH {
            return Err(too_deep(group));
        }

        self.following.push(group.clone());
        let found = self.find(&target, group);
        self.following.pop();

        let layers = found?;

        if layers.is_empty() {
            return Err(at(Error::new(
                path,
                format!("$extends refers to {target}, which is not a group"),
            )));
        }

        Ok(layers
            .into_iter()
            .map(|layer| Layer { copied: true, ..layer })
            .collect())
    }

    /// The layers of the group at `target`, which `group` extends. Empty if it
    /// is not a group.
    ///
    /// A group can extend one that is inside it. Its own `$extends` is then
    /// ignored on the way there.
    fn find(&mut self, target: &str, group: &Layer<'a>) -> Result<Vec<Layer<'a>>> {
        let mut layers = self.layers(vec![self.root.clone()], Some(group))?;

        for name in target.split('.') {
            layers = self.layers(members(&layers, name), Some(group))?;
        }

        Ok(layers)
    }

    /// Count a copied member, and fail if there are more than the limit.
    fn count(&mut self, name: &str, value: &Json) -> Result<()> {
        // The members of a group are counted when it is merged.
        let inside = match value {
            Json::Object(object) if is_group(name, object) => 0,
            value => size(value),
        };

        self.copied = self.copied.saturating_add(1 + inside);

        if self.copied > self.limit {
            return Err(Error::new(
                "",
                format!("$extends copies more than {} members", self.limit),
            ));
        }

        Ok(())
    }
}

/// The groups called `name` in the layers of a group, from the bottom to the
/// top. A token replaces what is below it, so only the groups above the last
/// one count.
fn members<'a>(layers: &[Layer<'a>], name: &str) -> Vec<Layer<'a>> {
    let mut found = Vec::new();

    for layer in layers.iter().rev() {
        match layer.object.get(name) {
            None => {}
            Some(Json::Object(object)) if is_group(name, object) => found.push(Layer {
                path: Rc::from(child(&layer.path, name)),
                object,
                copied: layer.copied,
            }),
            Some(_) => break,
        }
    }

    found.reverse();

    found
}

/// The groups written directly inside a group.
fn groups_in<'a>(group: &Layer<'a>) -> Vec<Layer<'a>> {
    group
        .object
        .keys()
        .flat_map(|name| members(slice::from_ref(group), name))
        .collect()
}

/// Leave out each layer that is there again higher up. The higher one replaces
/// everything the lower one has.
///
/// Without this, a group could have twice as many layers as the one it extends,
/// and a chain of them would never finish.
fn distinct(layers: Vec<Layer>) -> Vec<Layer> {
    let mut seen = HashSet::new();

    let mut kept: Vec<Layer> = layers
        .into_iter()
        .rev()
        .filter(|layer| seen.insert(ptr::from_ref(layer.object)))
        .collect();

    kept.reverse();

    kept
}

/// The problem with groups that extend each other in a circle. It is reported
/// at the last one, which leads back to the first. `None` if there are none.
fn cycle(groups: &[Layer]) -> Option<Error> {
    let (first, last) = (groups.first()?, groups.last()?);

    let chain: Vec<&str> = groups
        .iter()
        .chain([first])
        .map(|group| &*group.path)
        .collect();

    Some(
        Error::new(
            &last.path,
            format!("$extends forms a cycle: {}", chain.join(" -> ")),
        )
        .at(&[key(last.object).unwrap_or("$extends")]),
    )
}

/// The problem with a group past [`MAX_DEPTH`].
fn too_deep(group: &Layer) -> Error {
    Error::new(
        &group.path,
        format!("$extends goes more than {MAX_DEPTH} levels deep"),
    )
}

/// How many members and items a value has, including those inside them.
fn size(value: &Json) -> usize {
    match value {
        Json::Object(object) => object.len() + object.values().map(size).sum::<usize>(),
        Json::Array(items) => items.len() + items.iter().map(size).sum::<usize>(),
        _ => 0,
    }
}

/// The property that a group uses to extend another: `$extends`, or a `$ref`
/// beside members.
fn key(object: &Object) -> Option<&'static str> {
    ["$extends", "$ref"]
        .into_iter()
        .find(|key| object.contains_key(*key))
}

/// The path of the group that a group extends, through `$extends` or a `$ref`
/// beside members.
fn extended(object: &Object, path: &str) -> Result<Option<String>> {
    let target = match (object.get("$extends"), object.get("$ref")) {
        (Some(_), Some(_)) => {
            return Err(Error::new(path, "has both $extends and $ref"));
        }
        (Some(target), None) => target,
        (None, Some(target)) => {
            return extended_by_ref(object).map(Some).ok_or_else(|| {
                Error::new(
                    path,
                    format!("$ref beside members must refer to a group, not {target}"),
                )
            });
        }
        (None, None) => return Ok(None),
    };

    match (reference(target), pointer(target)) {
        (Some(target), _) => Ok(Some(target.to_owned())),
        (None, Some(pointer)) => dotted(pointer)
            .map(Some)
            .map_err(|error| Error::new(path, error)),
        (None, None) => Err(Error::new(
            path,
            "$extends must refer to a group, such as {base.group} or { \"$ref\": \"#/base/group\" }",
        )),
    }
}

/// The dotted path of the group that a group's `$ref` names. `None` if it
/// points to a `$` property, such as a token's `$value`.
fn extended_by_ref(object: &Object) -> Option<String> {
    let target = object.get("$ref")?.as_str()?;

    dotted(target)
        .ok()
        .filter(|path| !path.split('.').any(|name| name.starts_with('$')))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{document, lines, number, problems, px, value};
    use crate::value::{Dimension, DimensionUnit, Value};

    fn pixels(value: f64) -> Value {
        Value::Dimension(Dimension { value, unit: DimensionUnit::Px })
    }

    #[test]
    fn merges_inherited_members_under_local_ones() {
        let parsed = document(&json!({
            "field": {
                "$type": "dimension",
                "$description": "A form field.",
                "$extensions": { "org.example": 1 },
                "width": { "$value": px(100.0) },
                "padding": { "inner": { "$value": px(4.0) }, "outer": { "$value": px(8.0) } },
            },
            "wide": {
                "$extends": "{field}",
                "width": { "$value": px(200.0) },
                "padding": { "outer": { "$value": px(12.0) } },
            },
        }));

        let wide = parsed.group("wide").expect("wide is a group");

        assert_eq!(value(&parsed, "wide.width"), &pixels(200.0));
        assert_eq!(value(&parsed, "wide.padding.inner"), &pixels(4.0));
        assert_eq!(value(&parsed, "wide.padding.outer"), &pixels(12.0));
        assert_eq!(value(&parsed, "field.width"), &pixels(100.0));
        assert_eq!(wide.extends.as_deref(), Some("field"));
        assert_eq!(wide.description.as_deref(), Some("A form field."));
        assert_eq!(wide.extensions.get("org.example"), Some(&json!(1)));
    }

    #[test]
    fn local_properties_replace_inherited_ones() {
        let parsed = document(&json!({
            "old": { "$deprecated": "Use new.", "$type": "number", "n": { "$value": 1 } },
            "new": { "$extends": "{old}", "$deprecated": false },
        }));

        let replaced = parsed.token("new.n").expect("new.n is a token");
        let inherited = parsed.token("old.n").expect("old.n is a token");

        assert_eq!(replaced.deprecated, None);
        assert!(inherited.deprecated.is_some());
    }

    #[test]
    fn follows_chains_of_groups_written_with_ref() {
        let chain = json!({
            "c": { "z": number(3.0) },
            "b": { "$ref": "#/c", "y": number(2.0) },
            "a": { "$ref": "#/b", "x": number(1.0) },
            "d": { "$extends": "{b}", "w": number(0.0) },
        });

        let parsed = document(&chain);

        assert_eq!(value(&parsed, "a.z"), &Value::Number(3.0));
        assert_eq!(value(&parsed, "a.y"), &Value::Number(2.0));
        assert_eq!(value(&parsed, "d.z"), &Value::Number(3.0));
    }

    #[test]
    fn rejects_a_ref_beside_members_to_anything_but_a_group() {
        let value = json!({
            "a": { "n": number(1.0) },
            "b": { "$ref": "#/a/n/$value", "m": number(2.0) },
        });

        let both = json!({
            "a": { "n": number(1.0) },
            "b": { "$ref": "#/a", "$extends": "{a}", "m": number(2.0) },
        });

        assert_eq!(
            problems(&value),
            ["b: $ref beside members must refer to a group, not \"#/a/n/$value\""]
        );

        assert_eq!(problems(&both), ["b: has both $extends and $ref"]);
    }

    #[test]
    fn reads_a_ref_to_a_group_as_extends() {
        let parsed = document(&json!({
            "button": { "size": number(1.0), "gap": number(2.0) },
            "primary": { "$ref": "#/button", "gap": number(3.0) },
        }));

        let primary = parsed.group("primary").expect("primary is a group");

        assert_eq!(primary.extends.as_deref(), Some("button"));
        assert_eq!(value(&parsed, "primary.size"), &Value::Number(1.0));
        assert_eq!(value(&parsed, "primary.gap"), &Value::Number(3.0));
    }

    #[test]
    fn rejects_cycles() {
        let cycle = json!({
            "a": { "$extends": "{b}" },
            "b": { "$extends": "{a}" },
        });

        assert_eq!(problems(&cycle), ["b: $extends forms a cycle: a -> b -> a"]);

        let three = json!({
            "a": { "$extends": "{b}" },
            "b": { "$extends": "{c}" },
            "c": { "$extends": "{a}" },
        });

        assert_eq!(
            problems(&three),
            ["c: $extends forms a cycle: a -> b -> c -> a"]
        );
    }

    #[test]
    fn rejects_groups_that_end_up_inside_themselves() {
        let nested = json!({
            "a": { "b": { "$extends": "{c}" } },
            "c": { "d": { "$extends": "{a}" } },
        });

        assert_eq!(
            problems(&nested),
            ["c.d: $extends forms a cycle: a.b -> c.d -> a.b"]
        );
    }

    #[test]
    fn copies_what_a_group_inherits_through_the_group_around_it() {
        let parsed = document(&json!({
            "panel": {
                "header": { "size": number(1.0), "gap": number(2.0) },
                "footer": { "size": number(3.0) },
            },
            "card": { "$extends": "{panel}", "header": { "gap": number(4.0) } },
            "title": { "$extends": "{card.header}" },
            "end": { "$extends": "{card.footer}" },
        }));

        assert_eq!(value(&parsed, "title.size"), &Value::Number(1.0));
        assert_eq!(value(&parsed, "title.gap"), &Value::Number(4.0));
        // `card.footer` exists only because `card` inherits it.
        assert_eq!(value(&parsed, "end.size"), &Value::Number(3.0));
    }

    #[test]
    fn extends_a_neighbor_inside_a_group_that_extends_another() {
        let parsed = document(&json!({
            "base": { "one": { "x": number(1.0) }, "two": { "$extends": "{theme.one}" } },
            "theme": {
                "$extends": "{base}",
                "one": { "y": number(2.0) },
                "three": { "$extends": "{theme.one}" },
            },
        }));

        for path in ["base.two", "theme.two", "theme.three"] {
            assert_eq!(value(&parsed, &format!("{path}.x")), &Value::Number(1.0));
            assert_eq!(value(&parsed, &format!("{path}.y")), &Value::Number(2.0));
        }
    }

    #[test]
    fn extends_a_group_inside_itself() {
        let parsed = document(&json!({
            "a": { "$extends": "{a.b}", "b": { "x": number(1.0) } },
            "c": { "$extends": "{a.b}" },
        }));

        assert_eq!(value(&parsed, "a.x"), &Value::Number(1.0));
        assert_eq!(value(&parsed, "a.b.x"), &Value::Number(1.0));
        assert_eq!(value(&parsed, "c.x"), &Value::Number(1.0));
        assert!(parsed.get("c.b").is_none());
    }

    #[test]
    fn a_token_hides_the_inherited_group_it_replaces() {
        let hidden = json!({
            "base": { "size": { "small": number(1.0) } },
            "theme": { "$extends": "{base}", "size": number(2.0) },
            "other": { "$extends": "{theme.size}" },
        });

        assert_eq!(
            problems(&hidden),
            ["other: $extends refers to theme.size, which is not a group"]
        );
    }

    #[test]
    fn rejects_ancestors_tokens_and_plain_names() {
        let ancestor = json!({ "a": { "b": { "$extends": "{a}" } } });
        let token = json!({ "a": number(1.0), "b": { "$extends": "{a}" } });
        let plain = json!({ "a": {}, "b": { "$extends": "a" } });

        assert_eq!(
            problems(&ancestor),
            ["a.b: cannot extend a, which contains it"]
        );

        assert_eq!(
            problems(&token),
            ["b: $extends refers to a, which is not a group"]
        );

        assert_eq!(
            problems(&plain),
            [
                "b: $extends must refer to a group, such as {base.group} or \
                 { \"$ref\": \"#/base/group\" }"
            ]
        );
    }

    #[test]
    fn stops_expansion_that_doubles_at_every_level() {
        let mut doubling = json!({ "g0": { "a": number(1.0) } });

        for level in 1..20 {
            let previous = format!("{{g{}}}", level - 1);

            doubling[format!("g{level}")] = json!({
                "left": { "$extends": previous },
                "right": { "$extends": previous },
            });
        }

        let Some(document) = doubling.as_object() else {
            panic!("the document is an object");
        };

        let error = super::expand_within(document, 1000).expect_err("the expansion is too large");

        assert_eq!(lines(&error), ["$extends copies more than 1000 members"]);
    }

    /// Everything that is copied counts, wherever it is.
    #[test]
    fn counts_the_items_of_lists_and_the_extensions_of_groups() {
        let long: Vec<usize> = (0..500).collect();

        let lists = json!({
            "a": { "font": { "$type": "fontFamily", "$value": long } },
            "b": { "$extends": "{a}" },
        });

        let extensions = json!({
            "a": { "$extensions": { "org.example": { "list": long } } },
            "b": { "$extends": "{a}" },
        });

        for document in [lists, extensions] {
            let document = document.as_object().expect("is an object");
            let error = super::expand_within(document, 500).expect_err("copies too much");

            assert_eq!(lines(&error), ["$extends copies more than 500 members"]);
        }
    }

    #[test]
    fn follows_long_chains_but_not_endless_ones() {
        // Each group extends the next, or one inside it does. The first
        // follows all the others.
        let chain = |groups: usize, inside: bool| {
            let mut document = json!({});

            for index in 1..groups {
                let next = json!({ "$extends": format!("{{g{}}}", index + 1) });
                let group = if inside { json!({ "in": next }) } else { next };
                document[format!("g{index}")] = group;
            }

            document[format!("g{groups}")] = json!({ "a": number(1.0) });

            document
        };

        assert_eq!(
            value(&document(&chain(200, false)), "g1.a"),
            &Value::Number(1.0)
        );

        assert_eq!(document(&chain(90, true)).tokens().len(), 90);

        for inside in [false, true] {
            let found = problems(&chain(20_000, inside));

            assert!(
                found[0].ends_with("$extends goes more than 200 levels deep"),
                "{}",
                found[0]
            );
        }
    }

    #[test]
    fn expands_a_failed_extension_once() {
        // Without the cache, expanding g0 for every group that extends it would
        // take 2^40 steps.
        let mut doubling = json!({ "g0": { "$extends": "{gone}" } });

        for level in 1..40 {
            let previous = format!("{{g{}}}", level - 1);

            doubling[format!("g{level}")] = json!({
                "left": { "$extends": previous },
                "right": { "$extends": previous },
            });
        }

        assert_eq!(
            problems(&doubling),
            ["g0: $extends refers to gone, which is not a group"]
        );
    }

    #[test]
    fn reports_a_problem_once_and_not_in_every_copy() {
        let copied = json!({
            "base": { "$description": 4, "n": { "$type": "number", "$value": 1 } },
            "wide": { "$extends": "{base}" },
        });

        let values = json!({
            "base": { "$type": "number", "n": { "$value": true }, "m": { "$value": 1 } },
            "wide": { "$extends": "{base}" },
            // Only the copies of `m` in this group are wrong.
            "tint": { "$extends": "{base}", "$type": "color" },
        });

        assert_eq!(problems(&copied), ["base: $description must be a string"]);

        let found = problems(&values);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found[0].starts_with("base.n: "), "{found:?}");
        assert!(found[1].starts_with("tint.n: "), "{found:?}");
        assert!(found[2].starts_with("tint.m: "), "{found:?}");
    }

    #[test]
    fn reports_every_invalid_extension() {
        let invalid = json!({
            "a": { "$extends": "{missing}" },
            "b": { "c": { "$extends": "{b}" } },
        });

        assert_eq!(
            problems(&invalid),
            [
                "a: $extends refers to missing, which is not a group",
                "b.c: cannot extend b, which contains it",
            ]
        );
    }
}
