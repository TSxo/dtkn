//! Helpers for the unit tests.

use serde_json::{Value as Json, json};

use crate::{Group, Resolver, Type, Value, parse};

/// Parse a document. Panics if it has problems.
#[track_caller]
pub fn document(document: &Json) -> Group {
    parse(&document.to_string()).unwrap_or_else(|error| panic!("does not parse:\n{error}"))
}

/// The problems with a document, one per line. Panics if there are none.
#[track_caller]
pub fn problems(document: &Json) -> Vec<String> {
    match parse(&document.to_string()) {
        Ok(_) => panic!("parses, but should not"),
        Err(error) => lines(&error),
    }
}

/// Read a resolver document. Panics if it has problems.
#[track_caller]
pub fn resolver(document: &Json) -> Resolver {
    Resolver::parse(&document.to_string())
        .unwrap_or_else(|error| panic!("does not parse:\n{error}"))
}

/// The problems with a resolver document, one per line. Panics if there are
/// none.
#[track_caller]
pub fn resolver_problems(document: &Json) -> Vec<String> {
    match Resolver::parse(&document.to_string()) {
        Ok(_) => panic!("parses, but should not"),
        Err(error) => lines(&error),
    }
}

/// Each problem of an error, without its position. The tests in `position` and
/// `error` check positions.
pub fn lines(error: &crate::Error) -> Vec<String> {
    error
        .problems()
        .iter()
        .map(crate::Problem::unplaced)
        .collect()
}

/// The value of the token at a path. Panics if there is no token.
#[track_caller]
pub fn value<'a>(group: &'a Group, path: &str) -> &'a Value {
    group
        .token(path)
        .map_or_else(|| panic!("{path} is not a token"), |token| &token.value)
}

/// Read a value of a type. Panics if it is not valid.
#[track_caller]
pub fn decoded(kind: Type, json: &Json) -> Value {
    crate::value::decode(kind, json).unwrap_or_else(|error| panic!("does not decode: {error}"))
}

/// The problem with a value of a type. Panics if the value is valid.
#[track_caller]
pub fn rejected(kind: Type, json: &Json) -> String {
    match crate::value::decode(kind, json) {
        Ok(value) => panic!("decodes, but should not: {value:?}"),
        Err(error) => error,
    }
}

/// Black in sRGB, as JSON.
pub fn black() -> Json {
    json!({ "colorSpace": "srgb", "components": [0, 0, 0] })
}

/// A length in pixels, as JSON.
pub fn px(value: f64) -> Json {
    json!({ "value": value, "unit": "px" })
}

/// A number token, as JSON.
pub fn number(value: f64) -> Json {
    json!({ "$type": "number", "$value": value })
}

/// A function that loads files from memory.
pub fn files(files: &[(&'static str, Json)]) -> impl FnMut(&str) -> Result<String, String> + use<> {
    let files = files.to_vec();

    move |path| {
        files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, json)| json.to_string())
            .ok_or_else(|| "no such file".to_owned())
    }
}

/// A resolver with a `theme` modifier whose contexts set `surface`.
pub fn themed(default: Option<&str>) -> Resolver {
    let mut document = json!({
        "version": "2025.10",
        "modifiers": {
            "theme": {
                "contexts": {
                    "light": [{ "surface": number(1.0) }],
                    "dark": [{ "surface": number(0.0) }],
                },
            },
        },
        "resolutionOrder": [{ "$ref": "#/modifiers/theme" }],
    });

    if let Some(default) = default {
        document["modifiers"]["theme"]["default"] = json!(default);
    }

    resolver(&document)
}

/// A document from an earlier draft. Each token is on its own line, to check
/// the position of each note.
pub const EARLIER: &str = r##"{
  "brand": { "$type": "color", "$value": "#0066ff" },
  "gap": { "$type": "dimension", "$value": "4px" },
  "fade": { "$type": "transition", "$value": { "duration": "200ms", "delay": { "value": 0, "unit": "ms" }, "timingFunction": [0, 0, 1, 1] } }
}"##;

/// Each note or problem as `line:column: path`.
pub fn places<'a>(notes: impl IntoIterator<Item = &'a crate::Problem>) -> Vec<String> {
    notes
        .into_iter()
        .map(|note| {
            let at = note.position().expect("is placed");

            format!("{}:{}: {}", at.line, at.column, note.path())
        })
        .collect()
}
