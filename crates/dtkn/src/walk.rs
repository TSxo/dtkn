//! Collect the groups and tokens of a document, and check their names and `$`
//! properties. Types and references come later, in `resolve`.

use std::collections::HashMap;

use serde_json::Value as Json;

use crate::error::{Error, Result};
use crate::json::{Object, is_token};
use crate::path::{child, reference};
use crate::tree::{Deprecated, Extensions};
use crate::value::Type;

/// A group, before its tokens are resolved. `$extends` is already applied.
pub struct Draft {
    /// The group's own `$type`.
    pub kind: Option<Type>,

    /// The group's `$description`.
    pub description: Option<String>,

    /// Set if the group is deprecated, by its own `$deprecated` or that of the
    /// closest group around it that has one.
    pub deprecated: Option<Deprecated>,

    /// The group's `$extensions`.
    pub extensions: Extensions,

    /// The dotted path of the group in `$extends`.
    pub extends: Option<String>,

    /// The tokens and groups inside, in order.
    pub members: Vec<(String, Entry)>,
}

/// A token or group, before it is resolved.
pub enum Entry {
    /// A nested group.
    Group(Draft),

    /// A token.
    Token(Written),
}

/// A token, before its type and references are resolved.
pub struct Written {
    /// The token's own `$type`.
    pub kind: Option<Type>,

    /// The `$type` of the closest group around it that has one.
    pub inherited: Option<Type>,

    /// The token's `$description`.
    pub description: Option<String>,

    /// Set if the token is deprecated, by its own `$deprecated` or that of the
    /// closest group around it that has one.
    pub deprecated: Option<Deprecated>,

    /// The token's `$extensions`.
    pub extensions: Extensions,

    /// The `$value`. If the token has a `$ref` instead, this is `{ "$ref": …
    /// }`.
    pub value: Json,
}

/// What a `$deprecated` property says.
enum Status {
    /// No `$deprecated`. The group around it decides.
    Unset,

    /// `$deprecated: false`, which overrides the group around it.
    Current,

    /// `$deprecated: true`, or the reason as a string.
    Deprecated(Option<String>),
}

impl Status {
    /// The deprecation to use, given that of the group around it.
    fn apply(self, enclosing: Option<&Deprecated>) -> Option<Deprecated> {
        match self {
            Self::Unset => enclosing.cloned(),
            Self::Current => None,
            Self::Deprecated(reason) => Some(Deprecated { reason }),
        }
    }
}

/// The `$` properties of a group or token.
struct Properties {
    /// `$type`, if it is there.
    kind: Option<Type>,

    /// `$description`, if it is there.
    description: Option<String>,

    /// `$deprecated`.
    status: Status,

    /// `$extensions`.
    extensions: Extensions,

    /// The path of the group in `$extends`.
    extends: Option<String>,
}

/// Whether `$` properties are on a group or a token. Each allows different
/// ones.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holder {
    /// A group.
    Group,

    /// A token.
    Token,
}

/// Every group and token by its dotted path, for fast lookup.
pub struct Index<'a>(HashMap<String, &'a Entry>);

impl<'a> Index<'a> {
    /// Index everything in a group.
    pub fn new(root: &'a Draft) -> Self {
        let mut index = HashMap::new();
        collect(root, "", &mut index);

        Self(index)
    }

    /// The group or token at a dotted path.
    pub fn entry(&self, path: &str) -> Option<&'a Entry> {
        self.0.get(path).copied()
    }

    /// The token at a dotted path.
    pub fn token(&self, path: &str) -> Option<&'a Written> {
        match self.entry(path)? {
            Entry::Token(token) => Some(token),
            Entry::Group(_) => None,
        }
    }
}

/// Add everything in a group to an index.
fn collect<'a>(group: &'a Draft, path: &str, index: &mut HashMap<String, &'a Entry>) {
    for (name, entry) in &group.members {
        let path = child(path, name);

        if let Entry::Group(inner) = entry {
            collect(inner, &path, index);
        }

        index.insert(path, entry);
    }
}

/// Read the whole document.
pub fn walk(root: &Object) -> Result<Draft> {
    group(root, "", None, None)
}

/// Read the group `object`, and everything in it. `inherited` is the type and
/// `enclosing` the deprecation from the groups around it.
fn group(
    object: &Object,
    path: &str,
    inherited: Option<Type>,
    enclosing: Option<&Deprecated>,
) -> Result<Draft> {
    let own = properties(object, path, Holder::Group)?;
    let deprecated = own.status.apply(enclosing);
    let inherited = own.kind.or(inherited);
    let mut members = Vec::new();
    let mut problems = Vec::new();

    for (name, value) in object {
        if name.starts_with('$') && name != "$root" {
            continue;
        }

        let path = child(path, name);

        match member(name, value, &path, inherited, deprecated.as_ref()) {
            Ok(entry) => members.push((name.clone(), entry)),
            Err(error) => problems.push(error),
        }
    }

    if !problems.is_empty() {
        return Err(Error::combine(problems));
    }

    Ok(Draft {
        kind: own.kind,
        description: own.description,
        deprecated,
        extensions: own.extensions,
        extends: own.extends,
        members,
    })
}

/// Read one member of a group, and everything in it if it is a group.
fn member(
    name: &str,
    value: &Json,
    path: &str,
    inherited: Option<Type>,
    enclosing: Option<&Deprecated>,
) -> Result<Entry> {
    let root = name == "$root";

    if !root {
        check_name(name, path)?;
    }

    let Some(object) = value.as_object() else {
        return Err(Error::new(path, "must be an object: a token or a group"));
    };

    if is_token(object) {
        Ok(Entry::Token(token(object, path, inherited, enclosing)?))
    } else if root {
        Err(Error::new(path, "must be a token, with a $value"))
    } else {
        Ok(Entry::Group(group(object, path, inherited, enclosing)?))
    }
}

/// Read the token `object`. `inherited` is the type and `enclosing` the
/// deprecation from the groups around it.
fn token(
    object: &Object,
    path: &str,
    inherited: Option<Type>,
    enclosing: Option<&Deprecated>,
) -> Result<Written> {
    if let Some(name) = object.keys().find(|key| !key.starts_with('$')) {
        return Err(
            Error::new(path, format!("is a token, so it cannot contain {name}")).at(&[name]),
        );
    }

    let own = properties(object, path, Holder::Token)?;

    // If the token has a `$ref` instead of a `$value`, keep the reference as
    // its value.
    let value = match (object.get("$value"), object.get("$ref")) {
        (Some(_), Some(_)) => {
            return Err(Error::new(path, "has both $value and $ref").at(&["$ref"]));
        }
        (Some(value), None) => value.clone(),
        (None, Some(Json::String(target))) => serde_json::json!({ "$ref": target }),
        (None, _) => return Err(Error::new(path, "$ref must be a string").at(&["$ref"])),
    };

    Ok(Written {
        kind: own.kind,
        inherited,
        description: own.description,
        deprecated: own.status.apply(enclosing),
        extensions: own.extensions,
        value,
    })
}

/// Check that a name is not empty, does not start with `$`, and has no braces
/// or dots.
fn check_name(name: &str, path: &str) -> Result<()> {
    if name.is_empty() || name.starts_with('$') || name.contains(['{', '}', '.']) {
        let parent = path
            .strip_suffix(name)
            .map_or("", |parent| parent.strip_suffix('.').unwrap_or(parent));

        return Err(Error::new(
            path,
            "names cannot be empty, start with $, or contain braces or dots",
        )
        .named(parent, name));
    }

    Ok(())
}

/// Read the `$` properties of a group or token.
fn properties(object: &Object, path: &str, holder: Holder) -> Result<Properties> {
    let mut found = Properties {
        kind: None,
        description: None,
        status: Status::Unset,
        extensions: Extensions::default(),
        extends: None,
    };

    for (key, value) in object.iter().filter(|(key, _)| key.starts_with('$')) {
        let invalid = |what: &str| Error::new(path, format!("{key} must be {what}")).at(&[key]);

        match key.as_str() {
            "$type" => {
                let kind = value.as_str().and_then(Type::from_name);
                found.kind = Some(kind.ok_or_else(|| invalid("a token type, such as \"color\""))?);
            }
            "$description" => {
                let text = value.as_str().ok_or_else(|| invalid("a string"))?;
                found.description = Some(text.to_owned());
            }
            "$deprecated" => {
                found.status = match value {
                    Json::Bool(false) => Status::Current,
                    Json::Bool(true) => Status::Deprecated(None),
                    Json::String(reason) => Status::Deprecated(Some(reason.clone())),
                    _ => return Err(invalid("true, false, or a string")),
                };
            }
            "$extensions" => {
                let data = value.as_object().ok_or_else(|| invalid("an object"))?;
                found.extensions = Extensions::new(data.clone());
            }
            "$extends" if holder == Holder::Group => {
                found.extends = reference(value).map(str::to_owned);
            }
            "$value" | "$ref" if holder == Holder::Token => {}
            // The specification doesn't mention `$schema`, but its JSON Schema
            // allows it, so that editors can check the document.
            "$schema" if holder == Holder::Group && path.is_empty() => {
                value.as_str().ok_or_else(|| invalid("a string"))?;
            }
            "$root" if holder == Holder::Group => {}
            _ => {
                return Err(Error::new(path, format!("{key} is not supported here")).at(&[key]));
            }
        }
    }

    Ok(found)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{black, document, number, problems};
    use crate::tree::Deprecated;

    #[test]
    fn keeps_metadata_and_inherits_deprecation() {
        let parsed = document(&json!({
            "old": {
                "$type": "color",
                "$deprecated": "Use new instead.",
                "$extensions": { "org.example": true },
                "ink": { "$value": black() },
                "kept": { "$value": black(), "$deprecated": false },
            },
        }));

        let old = parsed.group("old").expect("old is a group");
        let ink = parsed.token("old.ink").expect("ink is a token");
        let kept = parsed.token("old.kept").expect("kept is a token");
        let reason = Some(Deprecated { reason: Some("Use new instead.".to_owned()) });

        assert_eq!(old.deprecated, reason);
        assert_eq!(old.extensions.get("org.example"), Some(&json!(true)));
        assert_eq!(ink.deprecated, reason);
        assert_eq!(kept.deprecated, None);
    }

    #[test]
    fn rejects_names_with_dots_or_braces() {
        let dotted = json!({ "a.b": number(1.0) });
        let braced = json!({ "{a}": number(1.0) });

        let rule = "names cannot be empty, start with $, or contain braces or dots";

        assert_eq!(problems(&dotted), [format!("a.b: {rule}")]);
        assert_eq!(problems(&braced), [format!("{{a}}: {rule}")]);
    }

    #[test]
    fn allows_a_schema_only_at_the_root() {
        let schema = "https://www.designtokens.org/schemas/2025.10/format.json";
        let root = json!({ "$schema": schema, "a": number(1.0) });
        let nested = json!({ "g": { "$schema": schema, "a": number(1.0) } });

        assert_eq!(document(&root).tokens().len(), 1);
        assert_eq!(problems(&nested), ["g: $schema is not supported here"]);
    }

    #[test]
    fn rejects_misplaced_properties_and_members() {
        let unknown_type = json!({ "a": { "$type": "size", "$value": 1 } });
        let both = json!({ "a": { "$ref": "#/b", "$value": 1 } });
        let child = json!({ "a": { "$type": "number", "$value": 1, "b": {} } });
        let group_root = json!({ "a": { "$root": { "b": {} } } });
        let scalar = json!({ "a": 1 });

        assert_eq!(
            problems(&unknown_type),
            ["a: $type must be a token type, such as \"color\""]
        );

        assert_eq!(problems(&both), ["a: has both $value and $ref"]);
        assert_eq!(problems(&child), ["a: is a token, so it cannot contain b"]);

        assert_eq!(
            problems(&group_root),
            ["a.$root: must be a token, with a $value"]
        );

        assert_eq!(
            problems(&scalar),
            ["a: must be an object: a token or a group"]
        );
    }

    #[test]
    fn reports_every_invalid_member() {
        let invalid = json!({
            "a": { "$type": "size", "$value": 1 },
            "b": { "c.d": { "$value": 1 }, "e": 1 },
            "f": number(1.0),
        });

        assert_eq!(
            problems(&invalid),
            [
                "a: $type must be a token type, such as \"color\"",
                "b.c.d: names cannot be empty, start with $, or contain braces or dots",
                "b.e: must be an object: a token or a group",
            ]
        );
    }
}
