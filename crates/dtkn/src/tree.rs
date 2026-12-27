//! A parsed document: groups, tokens, and their metadata.

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value as Json};

use crate::path::child;
use crate::value::{Type, Value};

/// A group of tokens and other groups. The document itself is a group too.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Group {
    /// The group's own `$type`. Tokens inside use it if they have no type of
    /// their own, and no closer group has one.
    pub kind: Option<Type>,

    /// The group's `$description`.
    pub description: Option<String>,

    /// Set if the group is deprecated, by its own `$deprecated` or that of the
    /// closest group around it that has one.
    pub deprecated: Option<Deprecated>,

    /// The group's `$extensions`.
    pub extensions: Extensions,

    /// The path of the group that this one extends. Its members are already
    /// included.
    pub extends: Option<String>,

    /// The tokens and groups inside, by name, in the order written.
    ///
    /// Members from an extended group come first. One that is replaced keeps
    /// its place.
    pub members: Vec<(String, Member)>,
}

impl Group {
    /// The member called `name`, directly in this group.
    #[must_use]
    pub fn member(&self, name: &str) -> Option<&Member> {
        self.members
            .iter()
            .find(|(member, _)| member == name)
            .map(|(_, member)| member)
    }

    /// The token or group at a dotted path, such as `color.accent`.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&Member> {
        match path.split_once('.') {
            None => self.member(path),
            Some((head, rest)) => match self.member(head)? {
                Member::Group(group) => group.get(rest),
                Member::Token(_) => None,
            },
        }
    }

    /// The token at a dotted path, such as `color.accent`.
    #[must_use]
    pub fn token(&self, path: &str) -> Option<&Token> {
        match self.get(path)? {
            Member::Token(token) => Some(token),
            Member::Group(_) => None,
        }
    }

    /// The group at a dotted path.
    #[must_use]
    pub fn group(&self, path: &str) -> Option<&Self> {
        match self.get(path)? {
            Member::Group(group) => Some(group),
            Member::Token(_) => None,
        }
    }

    /// Every token in this group and the groups inside it, with its path, in
    /// the order written.
    #[must_use]
    pub fn tokens(&self) -> Vec<(String, &Token)> {
        let mut found = Vec::new();
        self.collect("", &mut found);

        found
    }

    /// Add every token in this group to `found`. `path` is the path of the
    /// group.
    fn collect<'a>(&'a self, path: &str, found: &mut Vec<(String, &'a Token)>) {
        for (name, member) in &self.members {
            let path = child(path, name);

            match member {
                Member::Group(group) => group.collect(&path, found),
                Member::Token(token) => found.push((path, token)),
            }
        }
    }
}

/// Writes the group as DTCG. Every token has its own `$type`, and every
/// reference is replaced. `$extends` is left out, because the members it adds
/// are already there.
impl Serialize for Group {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.write(serializer, false)
    }
}

impl Group {
    /// Write the group. `enclosing` is whether the group around it is
    /// deprecated.
    fn write<S: Serializer>(&self, serializer: S, enclosing: bool) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        metadata(
            &mut map,
            self.description.as_ref(),
            self.deprecated.as_ref(),
            enclosing,
            &self.extensions,
        )?;

        for (name, member) in &self.members {
            let enclosing = self.deprecated.is_some();
            map.serialize_entry(name, &Inside { member, enclosing })?;
        }

        map.end()
    }
}

/// A token or group inside a group.
#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    /// A nested group.
    Group(Group),

    /// A token.
    Token(Token),
}

impl Serialize for Member {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Inside { member: self, enclosing: false }.serialize(serializer)
    }
}

/// A member to write inside a group.
struct Inside<'a> {
    /// The member.
    member: &'a Member,

    /// Whether the group is deprecated.
    enclosing: bool,
}

impl Serialize for Inside<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.member {
            Member::Group(group) => group.write(serializer, self.enclosing),
            Member::Token(token) => token.write(serializer, self.enclosing),
        }
    }
}

/// A token, with its final value.
///
/// You get tokens by reading a document. There is no `Default`, because a token
/// always has a value.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Token {
    /// The token's `$description`.
    pub description: Option<String>,

    /// Set if the token is deprecated, by its own `$deprecated` or that of the
    /// closest group around it that has one.
    pub deprecated: Option<Deprecated>,

    /// The token's `$extensions`.
    pub extensions: Extensions,

    /// The path of the token this one refers to, if its whole value is a
    /// reference, such as `{palette.black}`.
    ///
    /// This is the token named in the document. If that token is itself a
    /// reference, look it up to follow the chain.
    pub reference: Option<String>,

    /// The tokens that parts of the value refer to. For example, a border may
    /// take its color from another token.
    ///
    /// Use these to keep references in your output, such as `1px solid
    /// var(--palette-black)`. A part can be inside another, such as
    /// `/style/dashArray/0` in a border. Empty if the whole value is a
    /// reference.
    ///
    /// As with [`reference`](Self::reference), these are the tokens named in
    /// the document.
    pub parts: Vec<PartReference>,

    /// Other tokens that the value depends on, through a JSON Pointer to
    /// something smaller than a whole value, such as one component of a color.
    ///
    /// These can't be kept as references in formats such as CSS. They are here
    /// so that you can tell which tokens depend on which.
    pub pointers: Vec<PartReference>,

    /// The final value, with every reference replaced.
    pub value: Value,
}

impl Token {
    /// The token's type.
    #[must_use]
    pub const fn kind(&self) -> Type {
        self.value.kind()
    }
}

/// Writes the token as DTCG, with every reference replaced.
impl Serialize for Token {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.write(serializer, false)
    }
}

impl Token {
    /// Write the token. `enclosing` is whether the group around it is
    /// deprecated.
    fn write<S: Serializer>(&self, serializer: S, enclosing: bool) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        map.serialize_entry("$type", &self.kind())?;
        map.serialize_entry("$value", &self.value)?;

        metadata(
            &mut map,
            self.description.as_ref(),
            self.deprecated.as_ref(),
            enclosing,
            &self.extensions,
        )?;

        map.end()
    }
}

/// A reference from one part of a token's value to another token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartReference {
    /// Where the reference is in the value, as a JSON Pointer.
    ///
    /// For example, `/color` is a border's color, `/0/offsetY` is the vertical
    /// offset of the first shadow in a list, and `/1` is the whole second item.
    pub at: String,

    /// The path of the token it refers to, such as `palette.black`.
    pub token: String,
}

/// Marks a deprecated token or group. The default has no reason, like
/// `"$deprecated": true`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Deprecated {
    /// The reason, or what to use instead, if the document gives one.
    pub reason: Option<String>,
}

/// Written as `true`, or as the reason.
impl Serialize for Deprecated {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.reason {
            Some(reason) => serializer.serialize_str(reason),
            None => serializer.serialize_bool(true),
        }
    }
}

/// Extra data from `$extensions`, as JSON. Each tool uses its own key, such as
/// `org.example.tool`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extensions(Map<String, Json>);

impl Extensions {
    /// The extensions in `map`.
    pub(crate) const fn new(map: Map<String, Json>) -> Self {
        Self(map)
    }

    /// The data for one tool, by its key.
    #[must_use]
    pub fn get(&self, namespace: &str) -> Option<&Json> {
        self.0.get(namespace)
    }

    /// Read the data for one tool as a `T`. Returns `None` if there is none,
    /// and an error if the data doesn't fit.
    pub fn decode<'a, T: Deserialize<'a>>(
        &'a self,
        namespace: &str,
    ) -> Option<Result<T, serde_json::Error>> {
        self.0.get(namespace).map(T::deserialize)
    }

    /// Whether there is no extension data.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Every key and its data, in the order written.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Json)> {
        self.0
            .iter()
            .map(|(namespace, data)| (namespace.as_str(), data))
    }
}

impl Serialize for Extensions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

/// Write the `$description`, `$deprecated`, and `$extensions` that are set.
///
/// If the group around this one is deprecated (`enclosing`) and this is not,
/// it needs `"$deprecated": false`. Otherwise, it would be read back as
/// deprecated too.
fn metadata<M: SerializeMap>(
    map: &mut M,
    description: Option<&String>,
    deprecated: Option<&Deprecated>,
    enclosing: bool,
    extensions: &Extensions,
) -> Result<(), M::Error> {
    if let Some(description) = description {
        map.serialize_entry("$description", description)?;
    }

    if let Some(deprecated) = deprecated {
        map.serialize_entry("$deprecated", deprecated)?;
    } else if enclosing {
        map.serialize_entry("$deprecated", &false)?;
    }

    if !extensions.is_empty() {
        map.serialize_entry("$extensions", extensions)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value as Json, json};

    use crate::test_support::{black, document};

    #[test]
    fn finds_members_by_path_and_lists_tokens_in_order() {
        let parsed = document(&json!({
            "color": {
                "$type": "color",
                "ink": { "$value": black() },
                "accent": { "$root": { "$value": black() }, "muted": { "$value": "{color.ink}" } },
            },
        }));

        let paths: Vec<String> = parsed.tokens().into_iter().map(|(path, _)| path).collect();

        assert_eq!(
            paths,
            ["color.ink", "color.accent.$root", "color.accent.muted"]
        );

        assert!(parsed.group("color.accent").is_some());
        assert!(parsed.token("color.accent").is_none());
        assert!(parsed.token("color.ink.extra").is_none());
    }

    #[test]
    fn writes_which_members_of_a_deprecated_group_are_not_deprecated() {
        let parsed = document(&json!({
            "old": {
                "$deprecated": "Use new.",
                "$type": "number",
                "gone": { "$value": 1 },
                "kept": { "$value": 2, "$deprecated": false },
                "group": { "$deprecated": false, "inner": { "$value": 3 } },
            },
        }));

        let written = serde_json::to_value(&parsed).expect("can be written");
        let read = document(&written);

        assert_eq!(written["old"]["kept"]["$deprecated"], json!(false));
        assert_eq!(written["old"]["group"]["$deprecated"], json!(false));
        assert_eq!(written["old"]["group"]["inner"].get("$deprecated"), None);

        for (path, token) in parsed.tokens() {
            let again = read.token(&path).expect("is still a token");
            assert_eq!(again.deprecated, token.deprecated, "{path}");
        }
    }

    #[test]
    fn decodes_extension_data() {
        let parsed = document(&json!({
            "ink": {
                "$type": "color",
                "$value": black(),
                "$extensions": { "org.example": { "weight": 2 } },
            },
        }));

        let extensions = &parsed.token("ink").expect("ink is a token").extensions;
        let data: Option<Result<Map<String, Json>, _>> = extensions.decode("org.example");

        assert_eq!(
            data.and_then(Result::ok),
            json!({ "weight": 2 }).as_object().cloned()
        );

        assert!(extensions.decode::<String>("org.missing").is_none());
    }
}
