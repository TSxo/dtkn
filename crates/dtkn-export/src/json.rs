//! Write tokens as JSON: a flat object, or a DTCG document.

use dtkn::Group;
use serde_json::{Map, Value as Json};

/// Write one flat object, with each token's full path as its key.
///
/// ```
/// let tokens = dtkn::parse(
///     r#"{
///         "space": {
///             "$type": "dimension",
///             "small": { "$value": { "value": 4, "unit": "px" } }
///         }
///     }"#,
/// )?;
///
/// assert_eq!(
///     dtkn_export::json::flat(&tokens),
///     r#"{
///   "space.small": {
///     "value": 4,
///     "unit": "px"
///   }
/// }
/// "#
/// );
/// # Ok::<(), dtkn::Error>(())
/// ```
#[must_use]
pub fn flat(group: &Group) -> String {
    let tokens: Map<String, Json> = group
        .tokens()
        .into_iter()
        .map(|(path, token)| (path, to_json(&token.value)))
        .collect();

    pretty(&Json::Object(tokens))
}

/// Write a DTCG document with every reference replaced and a `$type` on every
/// token, for tools that can't follow references.
///
/// ```
/// let tokens = dtkn::parse(
///     r#"{
///         "size": { "$type": "number", "$value": 4 },
///         "gap": { "$value": "{size}" }
///     }"#,
/// )?;
///
/// assert_eq!(
///     dtkn_export::json::document(&tokens),
///     r#"{
///   "size": {
///     "$type": "number",
///     "$value": 4
///   },
///   "gap": {
///     "$type": "number",
///     "$value": 4
///   }
/// }
/// "#
/// );
/// # Ok::<(), dtkn::Error>(())
/// ```
#[must_use]
pub fn document(group: &Group) -> String {
    pretty(&to_json(group))
}

/// Convert tokens or values to JSON. This cannot fail, because their numbers
/// are always finite.
fn to_json(value: &impl serde::Serialize) -> Json {
    serde_json::to_value(value).expect("tokens convert to JSON")
}

/// Write JSON with an indent of two spaces and a newline at the end.
fn pretty(json: &Json) -> String {
    format!("{json:#}\n")
}

#[cfg(test)]
mod tests {
    use super::{document, flat};

    const TOKENS: &str = r#"{
        "size": {
            "$type": "number",
            "base": { "$value": 4 },
            "gap": { "$value": "{size.base}" }
        }
    }"#;

    #[test]
    fn writes_each_path_with_its_value() {
        let group = dtkn::parse(TOKENS).expect("the document is valid");

        assert_eq!(
            flat(&group),
            "{\n  \"size.base\": 4,\n  \"size.gap\": 4\n}\n"
        );
    }

    #[test]
    fn writes_a_document_with_the_same_values_and_no_references() {
        let values = |group: &dtkn::Group| {
            let tokens = group.tokens().into_iter();

            tokens
                .map(|(path, token)| (path, token.value.clone()))
                .collect::<Vec<_>>()
        };

        let group = dtkn::parse(TOKENS).expect("the document is valid");
        let written = document(&group);
        let read = dtkn::parse(&written).expect("the written document is valid");

        assert!(!written.contains("{size.base}"), "{written}");
        assert_eq!(values(&read), values(&group));
    }
}
