//! Groups and tokens as JSON objects: telling them apart and merging them.

use serde_json::{Map, Value as Json};

/// A JSON object, such as a group or a token.
pub type Object = Map<String, Json>;

/// A JSON text without the byte order mark that some editors on Windows put at
/// the start. The JSON parser would not accept it.
pub fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Whether a member is a group: an object that is not a token.
pub fn is_group(name: &str, object: &Object) -> bool {
    !name.starts_with('$') && !is_token(object)
}

/// Whether an object is a token. It is one if it has a `$value`, or if it has a
/// `$ref` and everything beside it is a `$` property, such as `{ "$type":
/// "color", "$ref": "#/base/ink/$value" }`.
///
/// An object with a `$ref` and members of its own is a group that extends
/// another.
pub fn is_token(object: &Object) -> bool {
    let members = object.keys().any(|name| !name.starts_with('$'));

    object.contains_key("$value") || (object.contains_key("$ref") && !members)
}

/// Add a member. If it is a group and one with the same name exists, the two
/// are merged. Anything else replaces what was there.
pub fn merge(into: &mut Object, name: &str, value: Json) {
    let local = match value {
        Json::Object(local) if is_group(name, &local) => local,
        value => {
            into.insert(name.to_owned(), value);
            return;
        }
    };

    match into.get_mut(name) {
        Some(Json::Object(inherited)) if is_group(name, inherited) => {
            for (key, item) in local {
                merge(inherited, &key, item);
            }
        }
        _ => {
            into.insert(name.to_owned(), Json::Object(local));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Convert `json` to an object.
    fn object(json: Json) -> Object {
        match json {
            Json::Object(object) => object,
            _ => panic!("not an object: {json}"),
        }
    }

    #[test]
    fn tells_tokens_from_groups() {
        let token = object(json!({ "$value": 1 }));
        let referring = object(json!({ "$type": "color", "$ref": "#/base/ink/$value" }));
        let extending = object(json!({ "$ref": "#/base", "ink": { "$value": 1 } }));
        let group = object(json!({ "ink": { "$value": 1 } }));

        assert!(is_token(&token) && is_token(&referring));
        assert!(!is_token(&extending) && !is_token(&group));
        assert!(is_group("brand", &extending) && is_group("brand", &group));
        assert!(!is_group("$extensions", &group));
    }

    #[test]
    fn merges_groups_member_by_member_and_replaces_the_rest() {
        let mut into = object(json!({
            "color": { "$type": "color", "text": { "$value": 1 }, "link": { "$value": 2 } },
            "gap": { "$value": 4 }
        }));

        merge(
            &mut into,
            "color",
            json!({ "$type": "number", "text": { "$value": 3 } }),
        );

        merge(&mut into, "gap", json!({ "$value": 8 }));
        merge(&mut into, "new", json!({ "$value": 0 }));

        assert_eq!(
            Json::Object(into),
            json!({
                "color": { "$type": "number", "text": { "$value": 3 }, "link": { "$value": 2 } },
                "gap": { "$value": 8 },
                "new": { "$value": 0 }
            })
        );
    }
}
