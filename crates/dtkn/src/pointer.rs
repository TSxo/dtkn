//! JSON Pointers, such as `#/color/blue/$value`, or `/color/blue/$value`
//! without the `#`.

use serde_json::Value as Json;

/// The JSON Pointer in a reference such as `{ "$ref": "#/color/blue/$value" }`.
/// The object must have no other members.
pub fn pointer(value: &Json) -> Option<&str> {
    let object = value.as_object().filter(|object| object.len() == 1)?;

    object.get("$ref")?.as_str()
}

/// The segments of a JSON Pointer that starts with `#`, such as `#/color/blue`.
/// See [`split`]. If it cannot be read, the error says why.
pub fn segments(reference: &str) -> Result<Vec<String>, String> {
    let Some(after) = reference.strip_prefix('#') else {
        return Err(format!(
            "{reference} refers to another document; only pointers into this one, starting with \
             #, are supported"
        ));
    };

    let pointer = fragment(after, reference)?;

    Ok(pointer.and_then(split).unwrap_or_default())
}

/// The JSON Pointer in `after`, which is the part of `reference` after the `#`.
/// `None` if it is empty, which means the whole document.
pub fn fragment<'a>(after: &'a str, reference: &str) -> Result<Option<&'a str>, String> {
    if after.is_empty() {
        Ok(None)
    } else if !after.starts_with('/') {
        Err(format!(
            "{reference} is not a JSON Pointer: # must be followed by /"
        ))
    } else if split(after).is_none() {
        Err(format!(
            "{reference} is not a JSON Pointer: ~ must be followed by 0 or 1"
        ))
    } else {
        Ok(Some(after))
    }
}

/// The segments of a JSON Pointer without a `#`, such as `/color/blue`.
/// Replaces `~1` with `/`, and `~0` with `~`. An empty pointer has no segments.
/// `None` if it is not valid.
pub fn split(pointer: &str) -> Option<Vec<String>> {
    if pointer.is_empty() {
        return Some(Vec::new());
    }

    pointer
        .strip_prefix('/')?
        .split('/')
        .map(unescape)
        .collect()
}

/// Add `key` to the end of a JSON Pointer, escaping `~` and `/` in the key.
pub fn join(pointer: &str, key: &str) -> String {
    format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"))
}

/// The dotted path of the group or token that a JSON Pointer names. For
/// example, `#/a/b` names `a.b`.
pub fn dotted(pointer: &str) -> Result<String, String> {
    let segments = segments(pointer)?;
    let plain = !segments.is_empty() && segments.iter().all(|s| !s.is_empty() && !s.contains('.'));

    if plain {
        Ok(segments.join("."))
    } else {
        Err(format!("{pointer} does not name a group or token"))
    }
}

/// Replace the escapes in a segment of a JSON Pointer.
fn unescape(segment: &str) -> Option<String> {
    let mut plain = String::with_capacity(segment.len());
    let mut chars = segment.chars();

    while let Some(c) = chars.next() {
        match c {
            '~' => match chars.next()? {
                '0' => plain.push('~'),
                '1' => plain.push('/'),
                _ => return None,
            },
            c => plain.push(c),
        }
    }

    Some(plain)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_a_pointer_only_from_an_object_holding_nothing_else() {
        assert_eq!(pointer(&json!({ "$ref": "#/a" })), Some("#/a"));
        assert_eq!(pointer(&json!({ "$ref": "#/a", "$type": "color" })), None);
        assert_eq!(pointer(&json!({ "$ref": 4 })), None);
        assert_eq!(pointer(&json!("#/a")), None);
    }

    #[test]
    fn splits_pointers_reading_escapes() {
        assert_eq!(segments("#"), Ok(Vec::new()));
        assert_eq!(segments("#/a/b"), Ok(vec!["a".to_owned(), "b".to_owned()]));

        assert_eq!(
            segments("#/a~1b/c~0d"),
            Ok(vec!["a/b".to_owned(), "c~d".to_owned()])
        );

        assert_eq!(segments("#/~01"), Ok(vec!["~1".to_owned()]));

        assert_eq!(
            segments("#/a//b"),
            Ok(vec!["a".to_owned(), String::new(), "b".to_owned()])
        );
    }

    #[test]
    fn says_why_a_pointer_cannot_be_read() {
        for (pointer, why) in [
            ("other.json#/a", "refers to another document"),
            ("#a", "# must be followed by /"),
            ("#/a~2", "~ must be followed by 0 or 1"),
            ("#/a~", "~ must be followed by 0 or 1"),
        ] {
            let error = segments(pointer).expect_err("cannot be read");
            assert!(error.starts_with(pointer) && error.contains(why), "{error}");
        }
    }

    #[test]
    fn names_the_member_a_pointer_leads_to() {
        assert_eq!(dotted("#/color/blue"), Ok("color.blue".to_owned()));

        assert_eq!(
            dotted("#/color/blue/$value"),
            Ok("color.blue.$value".to_owned())
        );

        for pointer in ["#", "#/a//b", "#/a.b"] {
            assert_eq!(
                dotted(pointer),
                Err(format!("{pointer} does not name a group or token"))
            );
        }

        assert!(dotted("#a").is_err());
    }

    #[test]
    fn splits_what_it_joins() {
        let pointer = join(&join("", "a/b"), "c~1d");

        assert_eq!(pointer, "/a~1b/c~01d");

        assert_eq!(
            split(&pointer),
            Some(vec!["a/b".to_owned(), "c~1d".to_owned()])
        );

        assert_eq!(split(""), Some(Vec::new()));
        assert_eq!(split("a"), None);
        assert_eq!(split("/a~"), None);
    }
}
