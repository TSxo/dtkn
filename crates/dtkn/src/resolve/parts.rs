//! Find which tokens a value refers to, so that exporters can keep the
//! references.

use serde_json::Value as Json;

use super::place::{Place, locate, whole};
use crate::pointer::{join, pointer};
use crate::tree::PartReference;
use crate::value::{Type, places};
use crate::walk::Index;

/// The references in the parts of a value, each with its place as a JSON
/// Pointer. For example:
///
/// - `/color` in a border
/// - `/0/color` in the first shadow of a list
/// - `/1` for the whole second item
/// - `/dashArray/0` in a stroke style, or `/style/dashArray/0` in a border
///
/// The value must already be resolved, so every reference is known to be valid.
pub(super) fn part_references(index: &Index, kind: Type, value: &Json) -> Vec<PartReference> {
    let mut found = Vec::new();

    for (at, kind, part) in places(kind, value) {
        if let Some(token) = whole(index, part).ok().flatten() {
            found.push(PartReference { at, token });
            continue;
        }

        for mut inner in part_references(index, kind, part) {
            inner.at.insert_str(0, &at);
            found.push(inner);
        }
    }

    found
}

/// The tokens that other JSON Pointers in a value lead to, each with its place
/// as a JSON Pointer. Leaves out what [`part_references`] finds. The value must
/// already be resolved.
pub(super) fn pointer_references(
    index: &Index,
    value: &Json,
    parts: &[PartReference],
) -> Vec<PartReference> {
    /// The JSON Pointers in a value, each with its place in it.
    fn pointers(index: &Index, value: &Json) -> Vec<PartReference> {
        let inside = |key: &str, item: &Json| {
            let mut found = pointers(index, item);

            for reference in &mut found {
                reference.at.insert_str(0, &join("", key));
            }

            found
        };

        if let Some(target) = pointer(value) {
            return match locate(index, target) {
                Ok(Place::Token(token) | Place::Inside { token, .. }) => {
                    vec![PartReference { at: String::new(), token }]
                }
                Err(_) => Vec::new(),
            };
        }

        match value {
            Json::Object(object) => object
                .iter()
                .flat_map(|(key, item)| inside(key, item))
                .collect(),
            Json::Array(items) => items
                .iter()
                .enumerate()
                .flat_map(|(position, item)| inside(&position.to_string(), item))
                .collect(),
            _ => Vec::new(),
        }
    }

    let mut found = pointers(index, value);
    found.retain(|reference| !parts.iter().any(|part| part.at == reference.at));
    found
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use crate::test_support::{black, document, px};
    use crate::value::Type;
    use crate::{Options, PartReference, Rule, parse_with};

    /// The JSON Pointer to everything inside a value.
    fn everywhere(value: &Json, at: &str, found: &mut Vec<String>) {
        let inside: Vec<(String, &Json)> = match value {
            Json::Object(object) => object
                .iter()
                .map(|(key, value)| (key.clone(), value))
                .collect(),
            Json::Array(items) => (0..)
                .zip(items)
                .map(|(index, value): (usize, _)| (index.to_string(), value))
                .collect(),
            _ => Vec::new(),
        };

        for (key, value) in inside {
            let at = format!("{at}/{key}");

            everywhere(value, &at, found);
            found.push(at);
        }
    }

    /// A value of each type that has parts, and the places where a token can
    /// stand for one.
    fn composites() -> Vec<(Type, Json, &'static str)> {
        let line = json!({ "dashArray": [px(1.0), px(2.0)], "lineCap": "round" });

        let shadow = json!({
            "color": black(), "offsetX": px(1.0), "offsetY": px(2.0), "blur": px(3.0), "spread": px(4.0),
        });

        vec![
            (Type::StrokeStyle, line.clone(), "/dashArray/0 /dashArray/1"),
            (
                Type::Border,
                json!({ "color": black(), "width": px(1.0), "style": line }),
                "/color /style /style/dashArray/0 /style/dashArray/1 /width",
            ),
            (
                Type::Shadow,
                shadow.clone(),
                "/blur /color /offsetX /offsetY /spread",
            ),
            (
                Type::Shadow,
                json!([shadow]),
                "/0 /0/blur /0/color /0/offsetX /0/offsetY /0/spread",
            ),
            (
                Type::Gradient,
                json!([
                    { "color": black(), "position": 0.25 },
                    { "color": black(), "position": 0.75 },
                ]),
                "/0 /0/color /0/position /1 /1/color /1/position",
            ),
            (
                Type::Transition,
                json!({
                    "duration": { "value": 1, "unit": "s" },
                    "delay": { "value": 2, "unit": "s" },
                    "timingFunction": [0.25, 0.5, 0.75, 1],
                }),
                "/delay /duration /timingFunction",
            ),
            (
                Type::Typography,
                json!({
                    "fontFamily": ["Inter", "serif"], "fontSize": px(16.0), "fontWeight": 400,
                    "letterSpacing": px(1.0), "lineHeight": 1.5,
                }),
                "/fontFamily /fontSize /fontWeight /letterSpacing /lineHeight",
            ),
        ]
    }

    /// Resolving, recording, and linting must agree about where a reference can
    /// be. This puts one everywhere in a value of each type, as each type, and
    /// checks the ones that are resolved.
    #[test]
    fn records_and_lints_every_reference_that_is_resolved() {
        let alias = json!(["{", "part", "}"].concat());
        let pointer = json!({ "$ref": "#/part/$value" });

        for (kind, value, expected) in composites() {
            let mut places = Vec::new();
            everywhere(&value, "", &mut places);
            places.sort_unstable();

            for reference in [&alias, &pointer] {
                let mut recorded = Vec::new();

                for (at, part) in places
                    .iter()
                    .flat_map(|at| Type::ALL.iter().map(move |part| (at, part)))
                {
                    let mut referring = value.clone();
                    let inside = referring.pointer_mut(at).expect("the place exists");
                    let mut own = std::mem::replace(inside, reference.clone());

                    // The value of a gradient is always a list.
                    if *part == Type::Gradient {
                        own = json!([own]);
                    }

                    let text = json!({
                        "whole": { "$type": kind.name(), "$value": value },
                        "part": { "$type": part.name(), "$deprecated": true, "$value": own },
                        "token": { "$type": kind.name(), "$value": referring },
                    });

                    let Ok(parsed) = parse_with(&text.to_string(), &Options::default().lint(true))
                    else {
                        continue;
                    };

                    let token = parsed.tokens.token("token").expect("the token exists");
                    let whole = parsed.tokens.token("whole").expect("the token exists");

                    assert_eq!(token.value, whole.value, "{at}: {reference}");

                    let found: Vec<&str> = token
                        .parts
                        .iter()
                        .chain(&token.pointers)
                        .map(|part| part.at.as_str())
                        .collect();

                    assert_eq!(found, [at.as_str()], "{reference}");

                    assert!(
                        parsed
                            .warnings
                            .iter()
                            .any(|note| note.rule() == Some(Rule::DeprecatedReference)
                                && note.path() == "token"),
                        "{at}: {reference} is not linted"
                    );

                    recorded.extend(token.parts.iter().map(|part| part.at.clone()));
                }

                // Without this, a place that is wrongly refused would pass.
                assert_eq!(recorded.join(" "), expected, "{kind}: {reference}");
            }
        }
    }

    #[test]
    fn records_where_parts_refer_to_tokens() {
        let parsed = document(&json!({
            "ink": { "$type": "color", "$value": black() },
            "alias": { "$value": "{ink}" },
            "hair": { "$type": "dimension", "$value": px(0.5) },
            "dash": { "$type": "strokeStyle", "$value": { "dashArray": ["{hair}", px(2.0)], "lineCap": "round" } },
            "rule": {
                "$type": "border",
                "$value": { "color": "{alias}", "width": { "$ref": "#/hair/$value" }, "style": "solid" },
            },
            "lift": {
                "$type": "shadow",
                "$value": [
                    { "color": { "$ref": "#/ink/$value" }, "offsetX": px(0.0), "offsetY": "{hair}", "blur": px(1.0), "spread": px(0.0) },
                    "{base}",
                ],
            },
            "base": {
                "$type": "shadow",
                "$value": { "color": "{ink}", "offsetX": px(0.0), "offsetY": "{hair}", "blur": px(2.0), "spread": px(0.0) },
            },
            "tint": {
                "$type": "border",
                "$value": {
                    "color": { "colorSpace": "srgb", "components": [{ "$ref": "#/hair/$value/value" }, 0, 0] },
                    "width": px(1.0),
                    "style": "solid",
                },
            },
            "again": { "$value": "{rule}" },
        }));

        let listed = |found: &[PartReference]| {
            found
                .iter()
                .map(|PartReference { at, token }| format!("{at} {token}"))
                .collect::<Vec<_>>()
        };

        let parts = |path| listed(&parsed.token(path).expect("the token exists").parts);
        let pointers = |path| listed(&parsed.token(path).expect("the token exists").pointers);

        assert_eq!(parts("rule"), ["/color alias", "/width hair"]);

        assert_eq!(
            parts("lift"),
            ["/0/color ink", "/0/offsetY hair", "/1 base"]
        );

        assert_eq!(parts("base"), ["/color ink", "/offsetY hair"]);
        assert_eq!(parts("dash"), ["/dashArray/0 hair"]);
        assert_eq!(parts("tint"), Vec::<String>::new());
        assert_eq!(parts("again"), Vec::<String>::new());
        assert_eq!(pointers("tint"), ["/color/components/0 hair"]);
        assert_eq!(pointers("rule"), Vec::<String>::new());
        assert_eq!(pointers("again"), Vec::<String>::new());
    }
}
