//! Token types and their decoded values.
//!
//! Each value is decoded from JSON after its references are replaced, then
//! checked against the ranges the specification gives.
//!
//! You can also read one of these types on its own with serde. That checks only
//! that the JSON has the right form. It doesn't check ranges, so it accepts an
//! `alpha` of 7 or a font weight of 5000. To check everything, read a whole
//! document with [`parse`](crate::parse()).

mod check;
pub(crate) mod color;
mod decode;
mod dimension;
mod gradient;
mod kind;
mod motion;
mod number;
mod shadow;
mod stroke;
mod typography;

use check::{Check, finite, within};
pub use color::{Color, ColorSpace, Component};
pub use decode::Value;
pub(crate) use decode::decode;
pub use dimension::{Dimension, DimensionUnit};
pub use gradient::{Gradient, GradientStop};
pub use kind::Type;
pub(crate) use kind::{parts, places};
pub use motion::{CubicBezier, Duration, DurationUnit, Transition};
use number::{number, numbers};
pub use shadow::{Shadow, ShadowLayer};
pub use stroke::{Border, DashPattern, LineCap, StrokeName, StrokeStyle};
pub use typography::{FontFamily, FontWeight, Typography, WeightName};
