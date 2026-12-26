//! A color, which is the `$value` of a `color` token.

use serde::{Deserialize, Serialize};

use super::{ColorSpace, Component, convert, hex};
use crate::value::{Check, finite, within};

/// A color: three components in a color space, and an opacity.
///
/// If you build one yourself, or read one with serde, the components, opacity,
/// and hex code are not checked. [`parse`](crate::parse()) checks them.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    expecting = "a color: an object with colorSpace and components"
)]
pub struct Color {
    /// The color space the components are in.
    #[serde(rename = "colorSpace")]
    pub space: ColorSpace,

    /// The components, in the order the color space defines, such as red,
    /// green, and blue for sRGB.
    pub components: [Component; 3],

    /// The opacity, from 0 (transparent) to 1 (opaque).
    #[serde(
        default = "opaque",
        deserialize_with = "crate::value::number",
        serialize_with = "crate::value::number::write",
        skip_serializing_if = "is_opaque"
    )]
    pub alpha: f64,

    /// A `#rrggbb` fallback for tools that cannot use the color space.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hex: Option<String>,
}

impl Color {
    /// The color in gamma-encoded sRGB, as red, green, and blue.
    ///
    /// Each is from 0 to 1, unless the color is outside sRGB. A missing
    /// component counts as 0, and the opacity is ignored. Colors are converted
    /// as CSS Color Module Level 4 describes.
    ///
    /// ```
    /// let color: dtkn::value::Color = serde_json::from_value(serde_json::json!({
    ///     "colorSpace": "hsl",
    ///     "components": [120, 100, 25],
    /// }))?;
    /// let [r, g, b] = color.to_srgb();
    ///
    /// assert!(r.abs() < 1e-9 && (g - 0.5).abs() < 1e-9 && b.abs() < 1e-9);
    /// # Ok::<(), serde_json::Error>(())
    /// ```
    #[must_use]
    pub fn to_srgb(&self) -> [f64; 3] {
        // Converting there and back would change the last digits.
        if self.space == ColorSpace::Srgb {
            return convert::numbers(&self.components);
        }

        convert::gamma_srgb(self.to_linear_srgb())
    }

    /// The color in CIE XYZ, with a D65 white point. Colors with a D50 white
    /// point are adapted with the Bradford method. See
    /// [`to_srgb`](Self::to_srgb) for how missing components and opacity are
    /// treated.
    #[must_use]
    pub fn to_xyz_d65(&self) -> [f64; 3] {
        convert::to_xyz_d65(self.space, convert::numbers(&self.components))
    }

    /// The color's relative luminance, as WCAG 2.2 defines it, from 0 for black
    /// to 1 for white. The opacity is ignored.
    #[must_use]
    pub fn relative_luminance(&self) -> f64 {
        convert::relative_luminance(self.to_linear_srgb())
    }

    /// The contrast ratio of this color and `other`, as WCAG 2.2 defines it,
    /// from 1 to 21. The opacity of both is ignored, so blend a partly
    /// transparent color with its background first.
    #[must_use]
    pub fn contrast_ratio(&self, other: &Self) -> f64 {
        convert::contrast_ratio(self.relative_luminance(), other.relative_luminance())
    }

    /// The color in linear-light sRGB.
    fn to_linear_srgb(&self) -> [f64; 3] {
        convert::to_linear_srgb(self.space, convert::numbers(&self.components))
    }

    /// Check that the components fit the color space, and that the alpha and
    /// `hex` are valid.
    pub(in crate::value) fn check(&self) -> Check {
        let ranges = self.space.ranges();

        for (i, (component, range)) in self.components.iter().zip(ranges).enumerate() {
            if let Component::Number(value) = *component {
                let what = format!("{} component {}", self.space, i + 1);
                finite(value, &what)?;
                range.check(value, &what)?;
            }
        }

        within(self.alpha, 0.0, 1.0, "alpha")?;

        if let Some(fallback) = &self.hex
            && hex::rgb(fallback).is_none()
        {
            return Err(format!("hex {fallback} must be written as #rrggbb"));
        }

        Ok(())
    }
}

/// The opacity if none is given: opaque.
const fn opaque() -> f64 {
    1.0
}

/// Whether the opacity is the default. If so, it is not written.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes fields by reference"
)]
fn is_opaque(alpha: &f64) -> bool {
    *alpha >= 1.0
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;
    use crate::test_support::{decoded, rejected};
    use crate::value::{Type, Value};

    fn color(space: &str, components: &Json) -> Json {
        json!({ "colorSpace": space, "components": components })
    }

    #[test]
    fn reads_alpha_and_missing_components() {
        let gray = json!({ "colorSpace": "oklch", "components": [0.5, 0, "none"], "alpha": 0.5 });

        let expected = Color {
            space: ColorSpace::Oklch,
            components: [
                Component::Number(0.5),
                Component::Number(0.0),
                Component::Missing,
            ],
            alpha: 0.5,
            hex: None,
        };

        assert_eq!(decoded(Type::Color, &gray), Value::Color(expected));
    }

    #[test]
    fn is_opaque_unless_alpha_is_given() {
        let Value::Color(black) = decoded(Type::Color, &color("srgb", &json!([0, 0, 0]))) else {
            panic!("black is not a color");
        };

        assert_eq!(black.alpha, 1.0);
    }

    #[test]
    fn rejects_unknown_spaces_and_wrong_lengths() {
        let short = color("srgb", &json!([0, 0]));
        let cmyk = color("cmyk", &json!([0, 0, 0]));

        assert_eq!(
            rejected(Type::Color, &short),
            "invalid length 2, expected an array of length 3"
        );

        assert!(rejected(Type::Color, &cmyk).starts_with("unknown variant `cmyk`"));
    }

    #[test]
    fn checks_alpha_and_hex() {
        let translucent = json!({ "colorSpace": "srgb", "components": [0, 0, 0], "alpha": 1.2 });
        let short_hex = json!({ "colorSpace": "srgb", "components": [0, 0, 0], "hex": "#00000" });
        let upper_hex = json!({ "colorSpace": "srgb", "components": [0, 0, 0], "hex": "#ABCDEF" });

        assert_eq!(
            rejected(Type::Color, &translucent),
            "alpha must be from 0 to 1"
        );

        assert_eq!(
            rejected(Type::Color, &short_hex),
            "hex #00000 must be written as #rrggbb"
        );

        assert!(matches!(decoded(Type::Color, &upper_hex), Value::Color(_)));
    }
}
