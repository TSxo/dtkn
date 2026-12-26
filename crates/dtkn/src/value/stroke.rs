//! Line styles and borders.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value as Json;

use super::{Check, Color, Dimension};
use crate::strict;

/// A named line style, or a dash pattern with its line caps.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum StrokeStyle {
    /// A named style, such as `dashed`.
    Named(StrokeName),

    /// A dash pattern.
    Pattern(DashPattern),
}

impl StrokeStyle {
    /// Check that a dash pattern has at least one length, and that each one is
    /// valid.
    pub(super) fn check(&self) -> Check {
        let Self::Pattern(pattern) = self else {
            return Ok(());
        };

        if pattern.dash_array.is_empty() {
            return Err("a dash pattern needs at least one length".into());
        }

        pattern.dash_array.iter().try_for_each(Dimension::check)
    }
}

impl<'de> Deserialize<'de> for StrokeStyle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Json::deserialize(deserializer)?;

        match &json {
            Json::String(_) => strict::read(&json).map(Self::Named),
            Json::Object(_) => strict::read(&json).map(Self::Pattern),
            _ => {
                return Err(D::Error::custom(format!(
                    "a stroke style must be a name or a dash pattern, not {json}"
                )));
            }
        }
        .map_err(D::Error::custom)
    }
}

/// A named line style, as in CSS.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StrokeName {
    /// `solid`.
    Solid,

    /// `dashed`.
    Dashed,

    /// `dotted`.
    Dotted,

    /// `double`.
    Double,

    /// `groove`.
    Groove,

    /// `ridge`.
    Ridge,

    /// `outset`.
    Outset,

    /// `inset`.
    Inset,
}

/// The lengths of the dashes and gaps, and how each dash ends.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    expecting = "a dash pattern: an object with dashArray and lineCap"
)]
pub struct DashPattern {
    /// The lengths of a dash, a gap, the next dash, and so on. A list with an
    /// odd number of lengths is used twice.
    pub dash_array: Vec<Dimension>,

    /// How each dash ends.
    pub line_cap: LineCap,
}

/// How the end of a dash is drawn.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LineCap {
    /// `round`: a semicircle past the end.
    Round,

    /// `butt`: square, at the end.
    Butt,

    /// `square`: square, past the end by half the width.
    Square,
}

/// A line's color, width, and style.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    expecting = "a border: an object with color, width, and style"
)]
pub struct Border {
    /// The color.
    pub color: Color,

    /// The width.
    pub width: Dimension,

    /// The style.
    pub style: StrokeStyle,
}

impl Border {
    /// Check the color, the width, and the style.
    pub(super) fn check(&self) -> Check {
        self.color.check()?;
        self.width.check()?;
        self.style.check()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{px, rejected};
    use crate::value::Type;

    #[test]
    fn reports_which_form_is_wrong() {
        let unknown_cap = json!({ "dashArray": [px(1.0)], "lineCap": "flat" });
        let no_lengths = json!({ "dashArray": [], "lineCap": "round" });

        assert!(rejected(Type::StrokeStyle, &json!("wavy")).starts_with("unknown variant `wavy`"));
        assert!(rejected(Type::StrokeStyle, &unknown_cap).starts_with("unknown variant `flat`"));

        assert_eq!(
            rejected(Type::StrokeStyle, &no_lengths),
            "a dash pattern needs at least one length"
        );
    }
}
