//! Read a token's value from JSON.

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::number::number;
use super::{
    Border, Check, Color, CubicBezier, Dimension, Duration, FontFamily, FontWeight, Gradient,
    Shadow, StrokeStyle, Transition, Type, Typography, finite,
};
use crate::strict;

/// The value of a token. The type of the token decides which one it is. Written
/// in the same form as a `$value`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum Value {
    /// A `color` value.
    Color(Color),

    /// A `dimension` value.
    Dimension(Dimension),

    /// A `fontFamily` value.
    FontFamily(FontFamily),

    /// A `fontWeight` value.
    FontWeight(FontWeight),

    /// A `duration` value.
    Duration(Duration),

    /// A `cubicBezier` value.
    CubicBezier(CubicBezier),

    /// A `number` value.
    Number(#[serde(serialize_with = "super::number::write")] f64),

    /// A `strokeStyle` value.
    StrokeStyle(StrokeStyle),

    /// A `border` value.
    Border(Border),

    /// A `transition` value.
    Transition(Transition),

    /// A `shadow` value.
    Shadow(Shadow),

    /// A `gradient` value.
    Gradient(Gradient),

    /// A `typography` value.
    Typography(Typography),
}

impl Value {
    /// The value's type.
    #[must_use]
    pub const fn kind(&self) -> Type {
        match self {
            Self::Color(_) => Type::Color,
            Self::Dimension(_) => Type::Dimension,
            Self::FontFamily(_) => Type::FontFamily,
            Self::FontWeight(_) => Type::FontWeight,
            Self::Duration(_) => Type::Duration,
            Self::CubicBezier(_) => Type::CubicBezier,
            Self::Number(_) => Type::Number,
            Self::StrokeStyle(_) => Type::StrokeStyle,
            Self::Border(_) => Type::Border,
            Self::Transition(_) => Type::Transition,
            Self::Shadow(_) => Type::Shadow,
            Self::Gradient(_) => Type::Gradient,
            Self::Typography(_) => Type::Typography,
        }
    }

    /// Check that the value is allowed by its type.
    fn check(&self) -> Check {
        match self {
            Self::Color(color) => color.check(),
            Self::Dimension(dimension) => dimension.check(),
            Self::FontFamily(family) => family.check(),
            Self::FontWeight(weight) => weight.check(),
            Self::Duration(duration) => duration.check(),
            Self::CubicBezier(curve) => curve.check(),
            Self::Number(number) => finite(*number, "a number"),
            Self::StrokeStyle(style) => style.check(),
            Self::Border(border) => border.check(),
            Self::Transition(transition) => transition.check(),
            Self::Shadow(shadow) => shadow.check(),
            Self::Gradient(gradient) => gradient.check(),
            Self::Typography(typography) => typography.check(),
        }
    }
}

/// Read a value of the given type, and check that it is valid. Its references
/// must already be replaced.
pub fn decode(kind: Type, json: &Json) -> Result<Value, String> {
    let value = match kind {
        Type::Color => Value::Color(read(json)?),
        Type::Dimension => Value::Dimension(read(json)?),
        Type::FontFamily => Value::FontFamily(read(json)?),
        Type::FontWeight => Value::FontWeight(read(json)?),
        Type::Duration => Value::Duration(read(json)?),
        Type::CubicBezier => Value::CubicBezier(read(json)?),
        Type::Number => Value::Number(number(json).map_err(|error| error.to_string())?),
        Type::StrokeStyle => Value::StrokeStyle(read(json)?),
        Type::Border => Value::Border(read(json)?),
        Type::Transition => Value::Transition(read(json)?),
        Type::Shadow => Value::Shadow(read(json)?),
        Type::Gradient => Value::Gradient(read(json)?),
        Type::Typography => Value::Typography(read(json)?),
    };

    value.check()?;

    Ok(value)
}

/// Read `json` as a `T`. If it fails, the message is serde's.
fn read<'a, T: Deserialize<'a>>(json: &'a Json) -> Result<T, String> {
    strict::read(json).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_support::{black, decoded, px, rejected};

    #[test]
    fn decodes_every_type() {
        let ease = json!([0.25, 0.1, 0.25, 1]);

        let layer = json!({
            "color": black(), "offsetX": px(0.0), "offsetY": px(1.0),
            "blur": px(2.0), "spread": px(0.0), "inset": true,
        });

        let transition = json!({
            "duration": { "value": 0.2, "unit": "s" },
            "delay": { "value": 0, "unit": "ms" },
            "timingFunction": ease,
        });

        let typography = json!({
            "fontFamily": "Inter", "fontSize": px(10.0), "fontWeight": 400,
            "letterSpacing": px(0.0), "lineHeight": 1.4,
        });

        let examples = [
            (Type::Color, black()),
            (Type::Dimension, px(0.5)),
            (Type::FontFamily, json!(["Inter", "sans-serif"])),
            (Type::FontWeight, json!("semi-bold")),
            (Type::Duration, json!({ "value": 200, "unit": "ms" })),
            (Type::CubicBezier, ease),
            (Type::Number, json!(1.5)),
            (
                Type::StrokeStyle,
                json!({ "dashArray": [px(2.0), px(1.0)], "lineCap": "round" }),
            ),
            (
                Type::Border,
                json!({ "color": black(), "width": px(1.0), "style": "dashed" }),
            ),
            (Type::Transition, transition),
            (Type::Shadow, json!([layer, layer])),
            (Type::Gradient, json!([{ "color": black(), "position": 0 }])),
            (Type::Typography, typography),
        ];

        for (kind, json) in &examples {
            assert_eq!(decoded(*kind, json).kind(), *kind);
        }
    }

    #[test]
    fn describes_what_was_expected_in_token_terms() {
        assert_eq!(
            rejected(Type::Number, &json!("wide")),
            "invalid type: string \"wide\", expected a number"
        );

        assert_eq!(
            rejected(Type::Dimension, &json!({ "value": "4", "unit": "px" })),
            "invalid type: string \"4\", expected a number"
        );

        assert_eq!(
            rejected(Type::CubicBezier, &json!([0, 0, 1, "1"])),
            "invalid type: string \"1\", expected a number"
        );

        assert_eq!(
            rejected(Type::Border, &json!({ "color": "#fff" })),
            "invalid type: string \"#fff\", expected a color: an object with colorSpace and \
             components"
        );
    }
}
