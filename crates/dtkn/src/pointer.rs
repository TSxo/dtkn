//! JSON Pointers, such as `#/color/blue/$value`, or `/color/blue/$value`
//! without the `#`.

use std::borrow::Cow;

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

    Ok(pointer
        .and_then(|pointer| split(&pointer))
        .unwrap_or_default())
}

/// The JSON Pointer in `after`, which is the part of `reference` after the `#`.
/// See [`decode`]. `None` if it is empty, which means the whole document.
pub fn fragment<'a>(after: &'a str, reference: &str) -> Result<Option<Cow<'a, str>>, String> {
    let pointer = decode(after);

    if pointer.is_empty() {
        Ok(None)
    } else if !pointer.starts_with('/') {
        Err(format!(
            "{reference} is not a JSON Pointer: # must be followed by /"
        ))
    } else if split(&pointer).is_none() {
        Err(format!(
            "{reference} is not a JSON Pointer: ~ must be followed by 0 or 1"
        ))
    } else {
        Ok(Some(pointer))
    }
}

/// Replace percent-encoded characters, such as `%20` for a space. JSON Pointers
/// after a `#` can have them (RFC 6901, section 6).
///
/// A `%` without two hexadecimal digits after it stays, so that a name such as
/// `50%` can be written as it is.
pub fn decode(text: &str) -> Cow<'_, str> {
    if !text.contains('%') {
        return Cow::Borrowed(text);
    }

    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();

    while let [byte, after @ ..] = rest {
        if let (b'%', Some((digits, after))) = (byte, after.split_first_chunk())
            && let Some(decoded) = hex(*digits)
        {
            bytes.push(decoded);
            rest = after;
        } else {
            bytes.push(*byte);
            rest = after;
        }
    }

    // If the result is not text, nothing was meant to be decoded.
    String::from_utf8(bytes).map_or(Cow::Borrowed(text), Cow::Owned)
}

/// The byte that two hexadecimal digits stand for.
fn hex(digits: [u8; 2]) -> Option<u8> {
    let [high, low] = digits.map(|digit| char::from(digit).to_digit(16));

    u8::try_from(high? * 16 + low?).ok()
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
    fn decodes_percent_encoded_characters() {
        for (reference, name) in [
            ("#/brand%20x", "brand x"),
            ("#/brand x", "brand x"),
            ("#/caf%C3%a9", "café"),
            ("#/c%25d", "c%d"),
            // The escapes of the pointer are read after that.
            ("#/a%7E1b", "a/b"),
            // These are not codes.
            ("#/50%", "50%"),
            ("#/50%-é", "50%-é"),
            ("#/%+1", "%+1"),
            ("#/%FF", "%FF"),
        ] {
            assert_eq!(segments(reference), Ok(vec![name.to_owned()]));
        }

        assert_eq!(
            segments("#%2Fa%2Fb"),
            Ok(vec!["a".to_owned(), "b".to_owned()])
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
