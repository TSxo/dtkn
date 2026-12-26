//! Lengths.

use serde::{Deserialize, Serialize};

use super::{Check, finite};

/// A length in pixels or root ems.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    expecting = "a dimension: an object with value and unit"
)]
pub struct Dimension {
    /// The number of units.
    #[serde(
        deserialize_with = "super::number",
        serialize_with = "super::number::write"
    )]
    pub value: f64,

    /// The unit.
    pub unit: DimensionUnit,
}

impl Dimension {
    /// Check that the value is finite.
    pub(super) fn check(&self) -> Check {
        finite(self.value, "a dimension")
    }
}

/// The unit of a [`Dimension`].
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum DimensionUnit {
    /// `px`: CSS pixels, 1/96 of an inch.
    Px,

    /// `rem`: multiples of the root font size.
    Rem,
}

impl DimensionUnit {
    /// The unit as the specification writes it, such as `px`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::Rem => "rem",
        }
    }
}
