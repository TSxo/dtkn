//! Shadows.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;

use super::{Check, Color, Dimension};
use crate::strict;

/// One or more shadow layers, drawn in order. A single shadow object is read as
/// one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow(pub Vec<ShadowLayer>);

impl Shadow {
    /// Check that there is at least one layer, and that each one is valid.
    pub(super) fn check(&self) -> Check {
        if self.0.is_empty() {
            return Err("a shadow needs at least one layer".into());
        }

        self.0.iter().try_for_each(|layer| {
            layer.color.check()?;
            layer.offset_x.check()?;
            layer.offset_y.check()?;
            layer.blur.check()?;

            layer.spread.check()
        })
    }
}

/// Written as an object if there is one layer, and as a list if there are more.
impl Serialize for Shadow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [layer] => layer.serialize(serializer),
            layers => layers.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Shadow {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Json::deserialize(deserializer)?;

        match &json {
            Json::Array(_) => strict::read(&json).map(Self),
            _ => strict::read(&json).map(|layer| Self(vec![layer])),
        }
        .map_err(D::Error::custom)
    }
}

/// One shadow.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    expecting = "a shadow: an object with color, offsetX, offsetY, blur, and spread"
)]
pub struct ShadowLayer {
    /// The color.
    pub color: Color,

    /// The horizontal offset.
    pub offset_x: Dimension,

    /// The vertical offset.
    pub offset_y: Dimension,

    /// The blur radius.
    pub blur: Dimension,

    /// How far the shadow grows beyond the shape.
    pub spread: Dimension,

    /// Whether the shadow is drawn inside the shape.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inset: bool,
}
