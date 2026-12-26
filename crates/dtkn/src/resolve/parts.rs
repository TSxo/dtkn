//! Find which tokens a value refers to, so that exporters can keep the
//! references.

use serde_json::{Map, Value as Json};

use super::place::{Place, locate, whole};
use crate::pointer::{join, pointer};
use crate::tree::PartReference;
use crate::value::{Type, parts};
use crate::walk::Index;

/// The references in the parts of a value, each with its place as a JSON
/// Pointer. For example:
///
/// - `/color` in a border
/// - `/0/color` in the first shadow of a list
/// - `/1` for the whole second item
/// - `/dashArray/0` in a stroke style
///
/// The value must already be resolved, so every reference is known to be valid.
pub(super) fn part_references(index: &Index, kind: Type, value: &Json) -> Vec<PartReference> {
    let target = |value: &Json| whole(index, value).ok().flatten();
    let mut found = Vec::new();

    let fields = |object: &Map<String, Json>, at: &str, found: &mut Vec<_>| {
        for &(name, _) in parts(kind) {
            if let Some(token) = object.get(name).and_then(target) {
                found.push(PartReference { at: format!("{at}/{name}"), token });
            }
        }
    };

    match value {
        Json::Array(items) if matches!(kind, Type::Shadow | Type::Gradient) => {
            for (position, item) in items.iter().enumerate() {
                match (target(item), item) {
                    (Some(token), _) => {
                        found.push(PartReference { at: format!("/{position}"), token });
                    }
                    (None, Json::Object(object)) => {
                        fields(object, &format!("/{position}"), &mut found);
                    }
                    (None, _) => {}
                }
            }
        }
        Json::Object(object) if kind == Type::StrokeStyle => {
            if let Some(Json::Array(lengths)) = object.get("dashArray") {
                for (position, length) in lengths.iter().enumerate() {
                    if let Some(token) = target(length) {
                        found.push(PartReference { at: format!("/dashArray/{position}"), token });
                    }
                }
            }
        }
        Json::Object(object) => fields(object, "", &mut found),
        _ => {}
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
    use serde_json::json;

    use crate::PartReference;
    use crate::test_support::{black, document, px};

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
