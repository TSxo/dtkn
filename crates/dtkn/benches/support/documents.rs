//! Create the token documents for the benchmarks.

use serde_json::{Map, Value as Json, json};

/// How many colors each hue has, the same number as in Radix Colors.
const STEPS: u32 = 12;

/// How many tokens [`palette`] makes for each hue: its colors, and four others
/// that refer to them.
pub const TOKENS_PER_HUE: u32 = STEPS + 4;

/// A design system with `hues` hues of twelve colors. For each hue, a surface
/// color, a text color, a border, and a shadow refer to them.
pub fn palette(hues: u32) -> Json {
    let mut palette = Map::new();
    let mut roles = Map::new();

    for hue in 0..hues {
        let name = format!("hue{hue}");
        let angle = f64::from(hue * 37 % 360);

        let steps: Map<String, Json> = (1..=STEPS)
            .map(|step| {
                let lightness = f64::from(step) / f64::from(STEPS);
                let color = json!({ "colorSpace": "oklch", "components": [lightness, 0.1, angle] });

                (step.to_string(), json!({ "$value": color }))
            })
            .collect();

        let step = |step: u32| format!("{{palette.{name}.{step}}}");

        let role = json!({
            "surface": { "$value": step(2) },
            "text": { "$value": step(12) },
            "border": {
                "$type": "border",
                "$value": { "color": step(7), "width": "{size.hair}", "style": "solid" },
            },
            "shadow": {
                "$type": "shadow",
                "$value": {
                    "color": step(9), "offsetX": "{size.none}", "offsetY": "{size.hair}",
                    "blur": "{size.blur}", "spread": "{size.none}",
                },
            },
        });

        palette.insert(name.clone(), Json::Object(steps));
        roles.insert(name, role);
    }

    let mut document = json!({
        "size": {
            "$type": "dimension",
            "none": { "$value": { "value": 0, "unit": "px" } },
            "hair": { "$value": { "value": 1, "unit": "px" } },
            "blur": { "$value": { "value": 4, "unit": "px" } },
        },
    });

    document["palette"] = Json::Object(palette);
    document["palette"]["$type"] = json!("color");
    document["role"] = Json::Object(roles);
    document["role"]["$type"] = json!("color");

    document
}

/// `length` number tokens. Each one after the first refers to the one before.
pub fn reference_chain(length: u32) -> Json {
    let mut document = json!({ "t0": { "$type": "number", "$value": 1 } });

    for index in 1..length {
        document[format!("t{index}")] = json!({ "$value": format!("{{t{}}}", index - 1) });
    }

    document
}

/// `length` border tokens. The parts of each one after the first are JSON
/// Pointers to the parts of the one before.
pub fn pointer_chain(length: u32) -> Json {
    let mut document = json!({
        "b0": {
            "$type": "border",
            "$value": {
                "color": { "colorSpace": "srgb", "components": [0, 0, 0] },
                "width": { "value": 1, "unit": "px" },
                "style": "solid",
            },
        },
    });

    for index in 1..length {
        let part = |name: &str| json!({ "$ref": format!("#/b{}/$value/{name}", index - 1) });

        document[format!("b{index}")] = json!({
            "$type": "border",
            "$value": { "color": part("color"), "width": part("width"), "style": part("style") },
        });
    }

    document
}

/// `levels` groups. Each one extends the one before and adds a token, so level
/// `n` has `n` more tokens than the first.
pub fn extends_chain(levels: u32) -> Json {
    let first: Map<String, Json> = (0..10)
        .map(|index| (format!("t{index}"), json!({ "$value": index })))
        .collect();

    let mut document = json!({ "g0": Json::Object(first) });
    document["g0"]["$type"] = json!("number");

    for level in 1..levels {
        document[format!("g{level}")] = json!({
            "$extends": format!("{{g{}}}", level - 1),
            format!("own{level}"): { "$value": level },
        });
    }

    document
}
