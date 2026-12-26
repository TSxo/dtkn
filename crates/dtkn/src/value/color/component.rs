//! One component of a color.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;

/// One color component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Component {
    /// A number in the color space's range for this component.
    Number(f64),

    /// The keyword `"none"`: a missing component, such as the hue of a gray.
    Missing,
}

/// Written as a number, or `"none"` for a missing component.
impl Serialize for Component {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Number(value) => crate::value::number::write(value, serializer),
            Self::Missing => serializer.serialize_str("none"),
        }
    }
}

impl<'de> Deserialize<'de> for Component {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Json::deserialize(deserializer)? {
            Json::Number(number) => number
                .as_f64()
                .map(Self::Number)
                .ok_or_else(|| D::Error::custom(format!("{number} is not a finite number"))),
            Json::String(keyword) if keyword == "none" => Ok(Self::Missing),
            json => Err(D::Error::custom(format!(
                "a color component must be a number or \"none\", not {json}"
            ))),
        }
    }
}
