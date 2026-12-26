//! Find where a JSON Pointer leads in a token document.

use serde_json::Value as Json;

use crate::path::{child, reference};
use crate::pointer::{pointer, segments};
use crate::walk::{Entry, Index};

/// Where a JSON Pointer leads.
pub(super) enum Place {
    /// The whole value of a token, such as `#/color/blue/$value`.
    Token(String),

    /// Something inside a token.
    Inside {
        /// The path of the token.
        token: String,

        /// The `$` property it is in, such as `$value`.
        property: String,

        /// The keys and indices after the property.
        rest: Vec<String>,
    },
}

/// Find where a JSON Pointer leads. This does not resolve anything.
pub(super) fn locate(index: &Index, pointer: &str) -> Result<Place, String> {
    let missing = || format!("refers to {pointer}, which does not exist");
    let mut segments = segments(pointer)?.into_iter();
    let mut path = String::new();

    while let Some(segment) = segments.next() {
        // A name cannot contain a dot. Without this check, `a.b` would be read
        // as `a` and then `b`.
        if segment.contains('.') {
            return Err(missing());
        }

        // Everything passed so far is a group, which has no `$value`.
        if segment.starts_with('$') && segment != "$root" && segment != "$value" {
            return Err(format!(
                "refers to {pointer}, but a reference cannot go to a property of a group"
            ));
        }

        path = child(&path, &segment);

        match index.entry(&path).ok_or_else(missing)? {
            Entry::Group(_) => {}
            Entry::Token(_) => {
                let rest: Vec<String> = segments.collect();

                return match rest.split_first() {
                    // This is the token with all its properties, not a value.
                    None => Err(format!(
                        "refers to {pointer}, which is a token, not a value; refer to its \
                         value as {pointer}/$value"
                    )),
                    Some((property, [])) if property == "$value" => Ok(Place::Token(path)),
                    Some((property, more)) => Ok(Place::Inside {
                        token: path,
                        property: property.clone(),
                        rest: more.to_vec(),
                    }),
                };
            }
        }
    }

    Err(format!(
        "refers to {pointer}, which is a group, not a token or a value"
    ))
}

/// The token that a value refers to, if the whole value is `{a.b}` or a pointer
/// to a `$value`.
pub(super) fn whole(index: &Index, value: &Json) -> Result<Option<String>, String> {
    if let Some(target) = reference(value) {
        return Ok(Some(target.to_owned()));
    }

    match pointer(value)
        .map(|pointer| locate(index, pointer))
        .transpose()?
    {
        Some(Place::Token(target)) => Ok(Some(target)),
        _ => Ok(None),
    }
}

/// Follow the segments of a JSON Pointer into a value.
pub(super) fn descend<'a>(value: &'a Json, rest: &[String]) -> Option<&'a Json> {
    rest.iter().try_fold(value, |value, segment| match value {
        Json::Object(object) => object.get(segment),
        Json::Array(items) => index(segment).and_then(|index| items.get(index)),
        _ => None,
    })
}

/// Read an array index: digits, without a leading zero.
fn index(segment: &str) -> Option<usize> {
    let digits = !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit());
    let plain = digits && (segment == "0" || !segment.starts_with('0'));

    plain.then(|| segment.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::index;

    #[test]
    fn reads_array_indices_as_json_pointer_writes_them() {
        assert_eq!(index("0"), Some(0));
        assert_eq!(index("12"), Some(12));
        assert_eq!(index("01"), None);
        assert_eq!(index("-"), None);
        assert_eq!(index(""), None);
    }
}
