//! Durations, easing curves, and transitions.

use serde::{Deserialize, Serialize};

use super::{Check, finite, within};

/// A length of time in milliseconds or seconds.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    expecting = "a duration: an object with value and unit"
)]
pub struct Duration {
    /// The number of units.
    #[serde(
        deserialize_with = "super::number",
        serialize_with = "super::number::write"
    )]
    pub value: f64,

    /// The unit.
    pub unit: DurationUnit,
}

impl Duration {
    /// The duration in milliseconds.
    #[must_use]
    pub fn milliseconds(&self) -> f64 {
        match self.unit {
            DurationUnit::Ms => self.value,
            DurationUnit::S => self.value * 1000.0,
        }
    }

    /// Check that the value is finite.
    pub(super) fn check(&self) -> Check {
        finite(self.value, "a duration")
    }
}

/// The unit of a [`Duration`].
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum DurationUnit {
    /// `ms`: milliseconds.
    Ms,

    /// `s`: seconds.
    S,
}

impl DurationUnit {
    /// The unit as the specification writes it, such as `ms`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ms => "ms",
            Self::S => "s",
        }
    }
}

/// An easing curve, as two control points: `[x1, y1, x2, y2]`. The x values
/// must be from 0 to 1. The y values can be any number.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct CubicBezier(
    #[serde(
        deserialize_with = "super::numbers",
        serialize_with = "super::number::write_all"
    )]
    pub [f64; 4],
);

impl CubicBezier {
    /// Check that the x values are from 0 to 1, and that the y values are
    /// finite.
    pub(super) fn check(&self) -> Check {
        let [x1, y1, x2, y2] = self.0;

        for value in [x1, y1, x2, y2] {
            finite(value, "a cubic Bézier coordinate")?;
        }

        within(x1, 0.0, 1.0, "a cubic Bézier x coordinate")?;
        within(x2, 0.0, 1.0, "a cubic Bézier x coordinate")
    }
}

/// An animated change: its length, delay, and easing.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    expecting = "a transition: an object with duration, delay, and timingFunction"
)]
pub struct Transition {
    /// How long the change takes.
    pub duration: Duration,

    /// How long to wait before it starts.
    pub delay: Duration,

    /// How it eases from start to end.
    pub timing_function: CubicBezier,
}

impl Transition {
    /// Check the duration, the delay, and the timing function.
    pub(super) fn check(&self) -> Check {
        self.duration.check()?;
        self.delay.check()?;
        self.timing_function.check()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_support::{decoded, rejected};
    use crate::value::{Type, Value};

    #[test]
    fn converts_seconds_to_milliseconds() {
        let Value::Duration(duration) =
            decoded(Type::Duration, &json!({ "value": 2, "unit": "s" }))
        else {
            panic!("expected a duration");
        };

        assert_eq!(duration.milliseconds(), 2000.0);
    }

    #[test]
    fn limits_only_the_x_coordinates_of_curves() {
        let overshoot = json!([0, -1.5, 1, 2.5]);
        let backwards = json!([1.5, 0, 0.5, 1]);

        assert_eq!(
            decoded(Type::CubicBezier, &overshoot),
            Value::CubicBezier(CubicBezier([0.0, -1.5, 1.0, 2.5]))
        );

        assert_eq!(
            rejected(Type::CubicBezier, &backwards),
            "a cubic Bézier x coordinate must be from 0 to 1"
        );

        assert_eq!(
            rejected(Type::CubicBezier, &json!([0, 0, 1])),
            "invalid length 3, expected an array of length 4"
        );
    }
}
