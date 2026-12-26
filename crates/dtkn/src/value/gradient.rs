//! Gradients.

use serde::{Deserialize, Serialize};

use super::{Check, Color, finite};

/// The color stops of a gradient. Whether it is linear or radial is up to the
/// tool that draws it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Gradient(pub Vec<GradientStop>);

impl Gradient {
    /// Check that there is at least one stop, and each stop's color and
    /// position.
    pub(super) fn check(&self) -> Check {
        if self.0.is_empty() {
            return Err("a gradient needs at least one stop".into());
        }

        self.0.iter().try_for_each(|stop| {
            stop.color.check()?;

            finite(stop.position, "a gradient position")
        })
    }
}

/// One color stop.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    expecting = "a gradient stop: an object with color and position"
)]
pub struct GradientStop {
    /// The color at this stop.
    pub color: Color,

    /// Where the stop is along the gradient, from 0 to 1. Values outside that
    /// range are kept as written; see [`GradientStop::clamped_position`].
    #[serde(
        deserialize_with = "super::number",
        serialize_with = "super::number::write"
    )]
    pub position: f64,
}

impl GradientStop {
    /// The position limited to 0 to 1, which is how the specification says to
    /// treat other values.
    #[must_use]
    pub const fn clamped_position(&self) -> f64 {
        self.position.clamp(0.0, 1.0)
    }
}
