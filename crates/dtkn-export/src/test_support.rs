//! Helpers for the unit tests.

use dtkn::Group;
use serde_json::{Value as Json, json};

/// The tokens in a document, which must be valid.
pub fn parse(document: &Json) -> Group {
    dtkn::parse(&document.to_string()).expect("the document is valid")
}

/// A color token.
pub fn color(space: &str, components: &Json) -> Json {
    json!({ "$type": "color", "$value": { "colorSpace": space, "components": components } })
}

/// The value of a dimension in pixels.
pub fn px(value: f64) -> Json {
    json!({ "value": value, "unit": "px" })
}

/// The declarations in a stylesheet with one rule.
pub fn declarations(css: &str) -> Vec<String> {
    css.lines()
        .filter_map(|line| line.strip_prefix("  "))
        .map(str::to_owned)
        .collect()
}
