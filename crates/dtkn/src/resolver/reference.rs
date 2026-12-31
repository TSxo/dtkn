//! References in a resolver document: what they point to, what the
//! specification forbids, and the keys written beside them.

use std::borrow::Cow;
use std::collections::BTreeSet;

use serde_json::Value as Json;

use crate::error::Error;
use crate::json::Object;
use crate::pointer::{self, split};

/// What the `$ref` of an object points to, and the keys beside it. `None` if
/// the object has no `$ref`.
pub(super) fn reference<'a>(
    object: &'a Object,
    at: &str,
) -> Result<Option<(&'a str, Object)>, Error> {
    let Some(target) = object.get("$ref") else {
        return Ok(None);
    };

    let Some(target) = target.as_str() else {
        return Err(Error::new(at, "$ref must be a string"));
    };

    let overrides = object
        .iter()
        .filter(|(key, _)| *key != "$ref")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();

    Ok(Some((target, overrides)))
}

/// The JSON Pointer in `after`, which is the part of `target` after the `#`.
/// `None` if it is empty.
pub(super) fn fragment(after: &str, target: &str, at: &str) -> Result<Option<String>, Error> {
    pointer::fragment(after, target)
        .map(|pointer| pointer.map(Cow::into_owned))
        .map_err(|error| Error::new(at, error))
}

/// The name in a pointer to a member of `holder`. For example, `/sets/<name>`
/// points to a member of `sets`.
pub(super) fn named(pointer: &str, holder: &str) -> Option<String> {
    match split(pointer)?.as_slice() {
        [first, name] if first == holder && !name.is_empty() => Some(name.clone()),
        _ => None,
    }
}

/// Report a source that points to a modifier or into the resolution order,
/// which the specification forbids.
pub(super) fn check_target(pointer: &str, target: &str, at: &str) -> Result<(), Error> {
    let within = |prefix: &str| pointer == prefix || pointer.starts_with(&format!("{prefix}/"));

    if within("/modifiers") {
        return Err(Error::new(
            at,
            format!("refers to {target}; a source cannot refer to a modifier"),
        ));
    }

    if within("/resolutionOrder") {
        return Err(Error::new(
            at,
            format!("refers to {target}; nothing may refer into the resolution order"),
        ));
    }

    Ok(())
}

/// What a reference points to, after the keys beside the `$ref` replace the
/// same keys in it. Their contents are not merged.
pub(super) fn with_overrides(target: &Json, overrides: Object, at: &str) -> Result<Json, Error> {
    if overrides.is_empty() {
        return Ok(target.clone());
    }

    let Json::Object(object) = target else {
        return Err(Error::new(
            at,
            "has keys beside $ref, but its target is not an object",
        ));
    };

    let mut object = object.clone();
    object.extend(overrides);

    Ok(Json::Object(object))
}

/// Whether an item is just a `$ref`, with no other keys, to one of the given
/// pointers.
pub(super) fn refers_to_one_of(item: &Json, pointers: &BTreeSet<String>) -> bool {
    item.as_object()
        .filter(|object| object.len() == 1)
        .and_then(|object| object.get("$ref"))
        .and_then(Json::as_str)
        .is_some_and(|target| pointers.contains(&*pointer::decode(target)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn names_only_a_direct_member_reading_escapes() {
        assert_eq!(named("/sets/base", "sets"), Some("base".to_owned()));
        assert_eq!(named("/sets/a~1b", "sets"), Some("a/b".to_owned()));
        assert_eq!(named("/sets/base/sources", "sets"), None);
        assert_eq!(named("/sets/", "sets"), None);
        assert_eq!(named("/modifiers/theme", "sets"), None);
        assert_eq!(named("", "sets"), None);
    }

    #[test]
    fn replaces_keys_of_the_target_without_merging_them() {
        let target = json!({ "a": { "b": 1 }, "c": 2 });
        let object = json!({ "$ref": "#/x", "a": { "d": 3 } });

        let (to, overrides) = reference(object.as_object().expect("is an object"), "at")
            .expect("reads")
            .expect("has a $ref");

        assert_eq!(to, "#/x");

        assert_eq!(
            with_overrides(&target, overrides.clone(), "at"),
            Ok(json!({ "a": { "d": 3 }, "c": 2 }))
        );

        assert_eq!(
            with_overrides(&json!(4), overrides, "at").map_err(|error| error.to_string()),
            Err("at: has keys beside $ref, but its target is not an object".to_owned())
        );
    }

    #[test]
    fn names_the_whole_target_when_its_fragment_is_not_a_pointer() {
        assert_eq!(
            fragment("a", "base.json#a", "at").map_err(|error| error.to_string()),
            Err("at: base.json#a is not a JSON Pointer: # must be followed by /".to_owned())
        );

        assert_eq!(fragment("", "base.json", "at"), Ok(None));
    }
}
