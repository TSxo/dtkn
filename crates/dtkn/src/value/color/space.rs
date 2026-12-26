//! The color spaces of the DTCG color module, and the range of each component.

use crate::value::kind::named;
use crate::value::{Check, within};

named! {
    /// A color space from the DTCG color module.
    #[derive(serde::Deserialize)]
    ColorSpace {
        /// `srgb`: red, green, and blue from 0 to 1.
        Srgb => "srgb",

        /// `srgb-linear`: linear-light red, green, and blue from 0 to 1.
        SrgbLinear => "srgb-linear",

        /// `hsl`: hue from 0 to 360, saturation and lightness from 0 to 100.
        Hsl => "hsl",

        /// `hwb`: hue from 0 to 360, whiteness and blackness from 0 to 100.
        Hwb => "hwb",

        /// `lab`: CIE lightness from 0 to 100, and signed a and b axes.
        Lab => "lab",

        /// `lch`: CIE lightness from 0 to 100, chroma of at least 0, and hue.
        Lch => "lch",

        /// `oklab`: Oklab lightness from 0 to 1, and signed a and b axes.
        Oklab => "oklab",

        /// `oklch`: Oklab lightness from 0 to 1, chroma of at least 0, and hue.
        Oklch => "oklch",

        /// `display-p3`: Display P3 red, green, and blue from 0 to 1.
        DisplayP3 => "display-p3",

        /// `a98-rgb`: Adobe RGB (1998) red, green, and blue from 0 to 1.
        A98Rgb => "a98-rgb",

        /// `prophoto-rgb`: `ProPhoto` RGB red, green, and blue from 0 to 1.
        ProphotoRgb => "prophoto-rgb",

        /// `rec2020`: ITU-R BT.2020 red, green, and blue from 0 to 1.
        Rec2020 => "rec2020",

        /// `xyz-d65`: CIE XYZ with a D65 white point, from 0 to 1.
        XyzD65 => "xyz-d65",

        /// `xyz-d50`: CIE XYZ with a D50 white point, from 0 to 1.
        XyzD50 => "xyz-d50",
    }
}

impl ColorSpace {
    /// The range of each component in this color space, in order.
    pub(super) const fn ranges(self) -> [Range; 3] {
        use Range::{Hue, Percent, Positive, Signed, Unit};

        match self {
            Self::Hsl | Self::Hwb => [Hue, Percent, Percent],
            Self::Lab => [Percent, Signed, Signed],
            Self::Lch => [Percent, Positive, Hue],
            Self::Oklab => [Unit, Signed, Signed],
            Self::Oklch => [Unit, Positive, Hue],
            _ => [Unit, Unit, Unit],
        }
    }
}

/// The values one component may take.
#[derive(Clone, Copy)]
pub(super) enum Range {
    /// From 0 to 1.
    Unit,

    /// From 0 to 100.
    Percent,

    /// From 0 up to, but not including, 360.
    Hue,

    /// At least 0.
    Positive,

    /// Any finite number.
    Signed,
}

impl Range {
    /// Check that `value`, which `what` names, is within this range.
    pub(super) fn check(self, value: f64, what: &str) -> Check {
        match self {
            Self::Unit => within(value, 0.0, 1.0, what),
            Self::Percent => within(value, 0.0, 100.0, what),
            Self::Hue if (0.0..360.0).contains(&value) => Ok(()),
            Self::Hue => Err(format!(
                "{what} must be from 0 up to, but not including, 360"
            )),
            Self::Positive if value >= 0.0 => Ok(()),
            Self::Positive => Err(format!("{what} must be at least 0")),
            Self::Signed => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use crate::test_support::{decoded, rejected};
    use crate::value::{Type, Value};

    /// A color in `space` with `components`.
    fn color(space: &str, components: &Json) -> Json {
        json!({ "colorSpace": space, "components": components })
    }

    #[test]
    fn checks_component_ranges_by_color_space() {
        let wide = color("lab", &json!([50, -120, 80]));
        let bright = color("srgb", &json!([1.5, 0, 0]));
        let full_turn = color("hsl", &json!([360, 50, 50]));
        let negative_chroma = color("oklch", &json!([0.5, -0.1, 0]));

        assert!(matches!(decoded(Type::Color, &wide), Value::Color(_)));

        assert_eq!(
            rejected(Type::Color, &bright),
            "srgb component 1 must be from 0 to 1"
        );

        assert_eq!(
            rejected(Type::Color, &full_turn),
            "hsl component 1 must be from 0 up to, but not including, 360"
        );

        assert_eq!(
            rejected(Type::Color, &negative_chroma),
            "oklch component 2 must be at least 0"
        );
    }
}
