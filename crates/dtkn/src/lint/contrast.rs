//! The `low-contrast` rule, which compares pairs of colors as WCAG 2.2
//! describes.

use super::Rule;
use crate::error::Problem;
use crate::tree::Group;
use crate::value::color::convert::{self, Vector};
use crate::value::{Color, Value};

/// The settings of [`Rule::LowContrast`].
///
/// ```
/// use dtkn::{Contrast, Pair, Wcag};
///
/// let settings = Contrast::default()
///     .pairs([
///         Pair::new("color.text", "color.background"),
///         Pair::new("color.heading", "color.background").large(true),
///     ])
///     .wcag(Wcag::Aaa);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Contrast {
    /// The colors to compare. Without any, the rule doesn't run.
    pub pairs: Vec<Pair>,

    /// The contrast to require. The default is AA.
    pub wcag: Wcag,
}

impl Contrast {
    /// Set the colors to compare.
    #[must_use]
    pub fn pairs(mut self, pairs: impl IntoIterator<Item = Pair>) -> Self {
        self.pairs = pairs.into_iter().collect();

        self
    }

    /// Set the contrast to require.
    #[must_use]
    pub const fn wcag(mut self, wcag: Wcag) -> Self {
        self.wcag = wcag;

        self
    }
}

/// Two colors to compare for [`Rule::LowContrast`], such as text and its
/// background.
///
/// Both are paths of tokens, not groups. For a group's own token, add `$root`,
/// such as `color.text.$root`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Pair {
    /// The path of the color in front.
    pub foreground: String,

    /// The path of the color behind it.
    pub background: String,

    /// Whether the pair is for large text, which needs less contrast. WCAG
    /// counts text as large from 18 point, or 14 point if it is bold.
    pub large: bool,
}

impl Pair {
    /// A pair for normal-sized text.
    pub fn new(foreground: impl Into<String>, background: impl Into<String>) -> Self {
        Self {
            foreground: foreground.into(),
            background: background.into(),
            large: false,
        }
    }

    /// Set whether the pair is for large text.
    #[must_use]
    pub const fn large(mut self, large: bool) -> Self {
        self.large = large;

        self
    }
}

/// How much contrast to require, as a level of WCAG 2.2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Wcag {
    /// 4.5:1, or 3:1 for large text (success criterion 1.4.3).
    #[default]
    Aa,

    /// 7:1, or 4.5:1 for large text (success criterion 1.4.6).
    Aaa,
}

impl Wcag {
    /// The lowest contrast ratio that passes.
    #[must_use]
    pub const fn minimum(self, large: bool) -> f64 {
        match (self, large) {
            (Self::Aa, false) | (Self::Aaa, true) => 4.5,
            (Self::Aa, true) => 3.0,
            (Self::Aaa, false) => 7.0,
        }
    }

    /// The name of the level, `AA` or `AAA`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aa => "AA",
            Self::Aaa => "AAA",
        }
    }
}

/// A note if `pair` has less contrast than `wcag` requires, or if it cannot be
/// measured.
pub(super) fn low_contrast(tokens: &Group, pair: &Pair, wcag: Wcag) -> Option<Problem> {
    let note = |path: &str, within: Vec<String>, message: String| {
        Some(Problem::note(path, within, Rule::LowContrast, message))
    };

    let unmeasured = |message: String| {
        let (foreground, background) = (&pair.foreground, &pair.background);

        note(
            "",
            Vec::new(),
            format!("the pair {foreground} on {background} {message}"),
        )
    };

    let color = |path: &str| match tokens.token(path).map(|token| &token.value) {
        Some(Value::Color(color)) => Ok(color),
        Some(_) => Err(format!("names {path}, which is not a color")),
        None if tokens.token(&format!("{path}.$root")).is_some() => Err(format!(
            "names {path}, which is a group; its root token is {path}.$root"
        )),
        None => Err(format!("names {path}, which is not a token")),
    };

    let srgb = Color::to_srgb;

    let foreground = match color(&pair.foreground) {
        Ok(color) => color,
        Err(message) => return unmeasured(message),
    };

    let background = match color(&pair.background) {
        Ok(color) => color,
        Err(message) => return unmeasured(message),
    };

    if background.alpha < 1.0 {
        return unmeasured(format!(
            "cannot be measured, because {} is partly transparent and the color behind it is \
             not known",
            pair.background
        ));
    }

    let behind = srgb(background);
    let front = blend(srgb(foreground), foreground.alpha, behind);
    let luminance = |c: Vector| convert::relative_luminance(convert::linear_srgb(c));
    let ratio = convert::contrast_ratio(luminance(front), luminance(behind));
    let minimum = wcag.minimum(pair.large);

    if ratio >= minimum {
        return None;
    }

    // Rounded down, so that a ratio just below the minimum is never shown as
    // reaching it.
    let shown = (ratio * 100.0).floor() / 100.0;
    let large = if pair.large { " for large text" } else { "" };

    note(
        &pair.foreground,
        vec!["$value".to_owned()],
        format!(
            "has a contrast ratio of {shown:.2}:1 against {}, less than the {minimum}:1 that \
             WCAG 2.2 {} requires{large}",
            pair.background,
            wcag.name()
        ),
    )
}

/// Draw `top` over `bottom` with the opacity `alpha`. This uses gamma-encoded
/// sRGB, like browsers do.
fn blend(top: Vector, alpha: f64, bottom: Vector) -> Vector {
    [0, 1, 2].map(|i| alpha.mul_add(top[i] - bottom[i], bottom[i]))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Contrast, Pair, Wcag};
    use crate::lint::Lints;
    use crate::lint::run::{warnings, warnings_with};

    /// A color token in sRGB, with each channel given as a byte.
    fn srgb(r: u8, g: u8, b: u8, alpha: f64) -> serde_json::Value {
        let unit = |byte: u8| f64::from(byte) / 255.0;

        json!({
            "$type": "color",
            "$value": { "colorSpace": "srgb", "components": [unit(r), unit(g), unit(b)], "alpha": alpha },
        })
    }

    #[test]
    fn warns_of_pairs_whose_contrast_ratio_is_below_the_wcag_minimum() {
        let tokens = json!({
            "white": srgb(255, 255, 255, 1.0),
            "passes": srgb(0x76, 0x76, 0x76, 1.0),
            "fails": srgb(0x77, 0x77, 0x77, 1.0),
            "text": { "$value": "{fails}" },
        });

        let pairs = |wcag: Wcag, pairs: Vec<Pair>| {
            Lints::default().low_contrast(Contrast::default().pairs(pairs).wcag(wcag))
        };

        assert_eq!(warnings(&tokens), Vec::<String>::new());

        assert_eq!(
            warnings_with(
                &tokens,
                &pairs(
                    Wcag::Aa,
                    vec![Pair::new("passes", "white"), Pair::new("text", "white")]
                )
            ),
            [
                "text: low-contrast: has a contrast ratio of 4.47:1 against white, less than the \
                 4.5:1 that WCAG 2.2 AA requires"
            ]
        );

        assert_eq!(
            warnings_with(
                &tokens,
                &pairs(Wcag::Aa, vec![Pair::new("fails", "white").large(true)])
            ),
            Vec::<String>::new()
        );

        assert_eq!(
            warnings_with(
                &tokens,
                &pairs(Wcag::Aaa, vec![Pair::new("passes", "white").large(true)])
            ),
            Vec::<String>::new()
        );

        assert_eq!(
            warnings_with(
                &tokens,
                &pairs(Wcag::Aaa, vec![Pair::new("passes", "white")])
            ),
            [
                "passes: low-contrast: has a contrast ratio of 4.54:1 against white, less than \
                 the 7:1 that WCAG 2.2 AAA requires"
            ]
        );
    }

    #[test]
    fn measures_pairs_across_color_spaces_and_lays_translucent_text_over_its_background() {
        let tokens = json!({
            "white": srgb(255, 255, 255, 1.0),
            "black": srgb(0, 0, 0, 1.0),
            "faint": srgb(0, 0, 0, 0.5),
            "veil": srgb(0, 0, 0, 0.5),
            "ink": { "$type": "color", "$value": { "colorSpace": "oklch", "components": [0.2, 0.05, 250] } },
            "paper": { "$type": "color", "$value": { "colorSpace": "lab", "components": [97, 0, "none"] } },
            "text": { "$root": srgb(0, 0, 0, 1.0) },
        });

        let lints = Lints::default().low_contrast(Contrast::default().pairs([
            Pair::new("ink", "paper"),
            Pair::new("faint", "white"),
            Pair::new("black", "veil"),
            Pair::new("black", "missing"),
            Pair::new("text", "white"),
        ]));

        assert_eq!(
            warnings_with(&tokens, &lints),
            [
                "faint: low-contrast: has a contrast ratio of 3.97:1 against white, less than the \
                 4.5:1 that WCAG 2.2 AA requires",
                ": low-contrast: the pair black on veil cannot be measured, because veil is \
                 partly transparent and the color behind it is not known",
                ": low-contrast: the pair black on missing names missing, which is not a token",
                ": low-contrast: the pair text on white names text, which is a group; its root \
                 token is text.$root",
            ]
        );
    }
}
