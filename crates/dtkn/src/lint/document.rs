//! Rules that need only the document: `deprecated-reference`, `hex-mismatch`,
//! `empty-group`, and `case-collision`.

use std::collections::HashMap;

use super::{Rule, references};
use crate::error::Problem;
use crate::path::child;
use crate::tree::{Group, Member, Token};
use crate::value::color::hex;
use crate::value::{Color, ColorSpace, Gradient, Shadow, Value};

/// Find a token that refers to a deprecated one, unless it is deprecated too.
pub(super) fn deprecated_references(
    tokens: &Group,
    path: &str,
    token: &Token,
    warnings: &mut Vec<Problem>,
) {
    if token.deprecated.is_some() {
        return;
    }

    for (at, target) in references(token) {
        let Some(deprecated) = tokens
            .token(target)
            .and_then(|found| found.deprecated.as_ref())
        else {
            continue;
        };
        let reason = deprecated
            .reason
            .as_ref()
            .map_or_else(String::new, |reason| format!(": {reason}"));

        warnings.push(Problem::note(
            path,
            at,
            Rule::DeprecatedReference,
            format!("refers to {target}, which is deprecated{reason}"),
        ));
    }
}

/// Find each `hex` code in a token that doesn't match its color. References are
/// skipped, because the token they refer to is checked.
pub(super) fn hex_mismatch(path: &str, token: &Token, warnings: &mut Vec<Problem>) {
    for (mut at, color) in colors(&token.value) {
        if let Some(message) = mismatch(color)
            && !is_reference(token, &at)
        {
            at.push("hex".to_owned());
            warnings.push(Problem::note(path, at, Rule::HexMismatch, message));
        }
    }
}

/// The colors in a value, each with its place in the token. A single shadow has
/// no index, although it can also be written as a list with one item.
fn colors(value: &Value) -> Vec<(Vec<String>, &Color)> {
    let at = |keys: &[&str]| keys.iter().map(|&key| key.to_owned()).collect();
    let item = |index: usize| at(&["$value", &index.to_string(), "color"]);

    match value {
        Value::Color(color) => vec![(at(&["$value"]), color)],
        Value::Border(border) => vec![(at(&["$value", "color"]), &border.color)],
        Value::Shadow(Shadow(layers)) => match layers.as_slice() {
            [layer] => vec![(at(&["$value", "color"]), &layer.color)],
            layers => (0..)
                .zip(layers)
                .map(|(index, layer)| (item(index), &layer.color))
                .collect(),
        },
        Value::Gradient(Gradient(stops)) => (0..)
            .zip(stops)
            .map(|(index, stop)| (item(index), &stop.color))
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether the part of a token at `at`, or something around it, is a reference.
fn is_reference(token: &Token, at: &[String]) -> bool {
    let single = matches!(&token.value, Value::Shadow(shadow) if shadow.0.len() == 1);

    references(token).any(|(mut place, _)| {
        // Leave out the index, as `colors` does.
        if single && place.get(1).is_some_and(|key| key == "0") {
            place.remove(1);
        }

        at.starts_with(&place)
    })
}

/// What is wrong with a color's `hex` code, if it doesn't match. Colors in
/// other spaces are converted to sRGB as CSS Color 4 describes. For these, each
/// channel may differ by one step, because tools round differently.
///
/// Colors outside sRGB are skipped, because tools have different ways to fit
/// them into it.
fn mismatch(color: &Color) -> Option<String> {
    let fallback = color.hex.as_ref()?;
    let srgb = color.to_srgb();
    // A channel up to half a step outside the range still rounds to a valid
    // byte.
    let half = 0.5 / 255.0;

    if srgb
        .iter()
        .any(|channel| !(-half..=1.0 + half).contains(channel))
    {
        return None;
    }

    let expected = bytes(srgb);
    let tolerance = u8::from(color.space != ColorSpace::Srgb);
    let written = hex::rgb(fallback);

    let differs = written.is_none_or(|written| {
        written
            .iter()
            .zip(expected)
            .any(|(written, expected)| written.abs_diff(expected) > tolerance)
    });

    differs.then(|| {
        format!(
            "has the hex fallback {fallback}, but its components give {}",
            hex::write(expected)
        )
    })
}

/// sRGB channels as bytes, each rounded to the nearest one.
fn bytes(srgb: [f64; 3]) -> [u8; 3] {
    srgb.map(|channel| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the value is clamped to 0–255 and rounded first"
        )]
        let byte = (channel.clamp(0.0, 1.0) * 255.0).round() as u8;

        byte
    })
}

/// Find groups with nothing in them, except the document itself. If one has a
/// `$type`, it is probably a token with no `$value`, and the note says so.
pub(super) fn empty_groups(group: &Group, path: &str, warnings: &mut Vec<Problem>) {
    if group.members.is_empty() && !path.is_empty() {
        let message = if group.kind.is_some() {
            "has a $type but no $value, tokens, or groups; a token needs a $value"
        } else {
            "has no tokens or groups"
        };

        warnings.push(Problem::note(
            path,
            Vec::new(),
            Rule::EmptyGroup,
            message.to_owned(),
        ));
    }

    for (name, member) in &group.members {
        if let Member::Group(inner) = member {
            empty_groups(inner, &child(path, name), warnings);
        }
    }
}

/// Find names that differ only in upper and lower case from an earlier name in
/// the same group. Checks `group` and every group inside it.
pub(super) fn case_collisions(group: &Group, path: &str, warnings: &mut Vec<Problem>) {
    // The first name with each spelling in lowercase.
    let mut first: HashMap<String, &str> = HashMap::new();

    for (name, member) in &group.members {
        let earlier = *first.entry(name.to_lowercase()).or_insert(name);

        if earlier != name {
            warnings.push(Problem::note(
                &child(path, name),
                Vec::new(),
                Rule::CaseCollision,
                format!(
                    "differs only in case from {}, so tools that change the case of names \
                     cannot tell them apart",
                    child(path, earlier)
                ),
            ));
        }

        if let Member::Group(inner) = member {
            case_collisions(inner, &child(path, name), warnings);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::lint::run::warnings;
    use crate::test_support::{black, number, places};
    use crate::{Options, parse_with};

    #[test]
    fn warns_of_names_that_differ_only_in_case() {
        let number = number(1.0);

        let tokens = json!({
            "color": { "text": number, "Text": number, "TEXT": number, "texts": number },
            "Size": { "sm": number },
            "size": { "md": number },
        });

        assert_eq!(
            warnings(&tokens),
            [
                "color.Text: case-collision: differs only in case from color.text, so tools \
                 that change the case of names cannot tell them apart",
                "color.TEXT: case-collision: differs only in case from color.text, so tools \
                 that change the case of names cannot tell them apart",
                "size: case-collision: differs only in case from Size, so tools \
                 that change the case of names cannot tell them apart",
            ]
        );
    }

    #[test]
    fn warns_of_current_tokens_that_refer_to_deprecated_ones() {
        let tokens = json!({
            "old": { "$type": "color", "$value": black(), "$deprecated": "use ink" },
            "text": { "$value": "{old}" },
            "line": { "$type": "border", "$value": { "color": "{old}", "width": { "value": 1, "unit": "px" }, "style": "solid" } },
            "legacy": { "$deprecated": true, "$value": "{old}" },
        });

        assert_eq!(
            warnings(&tokens),
            [
                "text: deprecated-reference: refers to old, which is deprecated: use ink",
                "line: deprecated-reference: refers to old, which is deprecated: use ink",
            ]
        );
    }

    #[test]
    fn places_a_reference_from_a_part_at_the_part() {
        let text = r#"{
  "old": { "$type": "color", "$value": { "colorSpace": "srgb", "components": [0, 0, 0] }, "$deprecated": true },
  "line": {
    "$type": "border",
    "$value": {
      "color": "{old}",
      "width": { "value": 1, "unit": "px" },
      "style": "solid"
    }
  }
}"#;

        let options = crate::Options::default().lint(true);

        let parsed = crate::parse_with(text, &options).expect("reads");
        let position = parsed.warnings[0].position().expect("is placed");

        assert_eq!((position.line, position.column), (6, 7));
    }

    #[test]
    fn warns_of_hex_fallbacks_that_differ_from_srgb_components() {
        let color =
            |hex: &str| json!({ "colorSpace": "srgb", "components": [0, 0.4, 1], "hex": hex });

        let tokens = json!({
            "$type": "color",
            "right": { "$value": color("#0066FF") },
            "wrong": { "$value": color("#0066fe") },
            // 0.3 × 255 is 76.5, exactly between two bytes.
            "half": {
                "$value": { "colorSpace": "srgb", "components": [0.3, 0.3, 0.3], "hex": "#4d4d4d" },
            },
        });

        assert_eq!(
            warnings(&tokens),
            ["wrong: hex-mismatch: has the hex fallback #0066fe, but its components give #0066ff"]
        );
    }

    #[test]
    fn warns_of_hex_fallbacks_inside_borders_shadows_and_gradients() {
        let text = r##"{
  "ink": { "$type": "color", "$value": { "colorSpace": "srgb", "components": [0, 0, 0], "hex": "#ffffff" } },
  "line": { "$type": "border", "$value": { "width": { "value": 1, "unit": "px" }, "style": "solid",
    "color": { "colorSpace": "srgb", "components": [0, 0, 0], "hex": "#ffffff" } } },
  "lift": { "$type": "shadow", "$value": { "offsetX": { "value": 1, "unit": "px" }, "offsetY": { "value": 1, "unit": "px" }, "blur": { "value": 1, "unit": "px" }, "spread": { "value": 1, "unit": "px" },
    "color": { "colorSpace": "srgb", "components": [0, 0, 0], "hex": "#ffffff" } } },
  "fade": { "$type": "gradient", "$value": [
    { "position": 0, "color": "{ink}" },
    { "position": 1, "color": { "colorSpace": "srgb", "components": [0, 0, 0], "hex": "#ffffff" } }
  ] },
  "same": { "$type": "border", "$value": { "color": "{ink}", "width": { "value": 1, "unit": "px" }, "style": "solid" } },
  "deep": { "$type": "shadow", "$value": { "color": "{ink}", "offsetX": { "value": 1, "unit": "px" }, "offsetY": { "value": 1, "unit": "px" }, "blur": { "value": 1, "unit": "px" }, "spread": { "value": 1, "unit": "px" } } },
  "list": { "$type": "shadow", "$value": ["{lift}"] }
}"##;

        let parsed = parse_with(text, &Options::default().lint(true)).expect("reads");

        // The tokens that refer to `ink` and `lift` are not reported again.
        assert_eq!(
            places(&parsed.warnings),
            ["2:89: ink", "4:63: line", "6:63: lift", "9:80: fade"]
        );
    }

    /// In sRGB, `color(display-p3 0.2 0.4 0.9)` is `#1b68ee`. A channel that is
    /// one step off is allowed, two is a mismatch, and a color outside sRGB is
    /// skipped.
    #[test]
    fn compares_hex_fallbacks_of_other_spaces_within_one_step() {
        let p3 = |components: [f64; 3], hex: &str| json!({ "$value": { "colorSpace": "display-p3", "components": components, "hex": hex } });

        let tokens = json!({
            "$type": "color",
            "exact": p3([0.2, 0.4, 0.9], "#1b68ee"),
            "rounded": p3([0.2, 0.4, 0.9], "#1c67ee"),
            "wrong": p3([0.2, 0.4, 0.9], "#1d68ee"),
            "wide": p3([1.0, 0.0, 0.0], "#ff0000"),
        });

        assert_eq!(
            warnings(&tokens),
            ["wrong: hex-mismatch: has the hex fallback #1d68ee, but its components give #1b68ee"]
        );
    }

    #[test]
    fn warns_of_empty_groups_but_not_an_empty_document() {
        assert_eq!(
            warnings(&json!({ "color": { "unused": {} } })),
            ["color.unused: empty-group: has no tokens or groups"]
        );

        assert_eq!(warnings(&json!({})), Vec::<String>::new());

        assert_eq!(
            warnings(&json!({ "gap": { "$type": "dimension", "$description": "Gaps" } })),
            [
                "gap: empty-group: has a $type but no $value, tokens, or groups; a token needs a \
              $value"
            ]
        );
    }
}
