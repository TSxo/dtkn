//! A CSS value that can be combined with the same value from another theme.

use std::fmt;

/// A CSS value, in parts. The parts show where its colors and references are,
/// which plain text would not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Expression {
    /// A color, such as `oklch(0.2 0 0)`.
    Color(String),

    /// A color for each theme, written as `light-dark()`.
    LightDark {
        /// The color in the light theme.
        light: Box<Self>,

        /// The color in the dark theme.
        dark: Box<Self>,
    },

    /// Anything else without parts, such as `4px`.
    Text(String),

    /// A reference to another token.
    Reference {
        /// The reference as CSS, such as `var(--color-text)`.
        css: String,

        /// The value that it leads to.
        value: Box<Self>,
    },

    /// Several values, such as the layers of a shadow.
    List {
        /// What goes between the values.
        separator: &'static str,

        /// The values.
        items: Vec<Self>,
    },
}

impl Expression {
    /// Values with spaces between them, such as `1px solid red`.
    pub(super) const fn spaced(items: Vec<Self>) -> Self {
        Self::List { separator: " ", items }
    }

    /// Values with commas between them, such as the layers of a shadow.
    pub(super) const fn listed(items: Vec<Self>) -> Self {
        Self::List { separator: ", ", items }
    }

    /// Combine this value with the one from the dark theme. Colors that differ
    /// become `light-dark()`. `None` if anything else differs.
    ///
    /// A reference is kept if it is the same in both themes. Two that differ
    /// are fine if they lead to the same value, which is then written instead.
    pub(super) fn light_dark(self, dark: Self) -> Option<Self> {
        match (self, dark) {
            (light, dark) if light.is_color() && dark.is_color() => {
                Some(if light.to_string() == dark.to_string() {
                    light
                } else {
                    Self::LightDark { light: Box::new(light), dark: Box::new(dark) }
                })
            }
            (Self::Reference { css, value }, Self::Reference { css: dark, .. }) if css == dark => {
                Some(Self::Reference { css, value })
            }
            (Self::Reference { value, .. }, dark) => value.light_dark(dark),
            (light, Self::Reference { value, .. }) => light.light_dark(*value),
            (Self::List { separator, items }, Self::List { items: dark, .. })
                if items.len() == dark.len() =>
            {
                let items = items
                    .into_iter()
                    .zip(dark)
                    .map(|(light, dark)| light.light_dark(dark))
                    .collect::<Option<_>>()?;

                Some(Self::List { separator, items })
            }
            (Self::Text(light), Self::Text(dark)) if light == dark => Some(Self::Text(light)),
            _ => None,
        }
    }

    /// The references in a color, as CSS. There is at most one for each theme.
    pub(super) fn references(&self) -> Vec<&str> {
        match self {
            Self::Reference { css, .. } => vec![css],
            Self::LightDark { light, dark } => [light.references(), dark.references()].concat(),
            Self::Color(_) | Self::Text(_) | Self::List { .. } => Vec::new(),
        }
    }

    /// Whether this is a color, or a reference to one.
    fn is_color(&self) -> bool {
        match self {
            Self::Color(_) | Self::LightDark { .. } => true,
            Self::Reference { value, .. } => value.is_color(),
            Self::Text(_) | Self::List { .. } => false,
        }
    }
}

/// Writes the value as CSS.
impl fmt::Display for Expression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Color(css) | Self::Text(css) | Self::Reference { css, .. } => f.write_str(css),
            Self::LightDark { light, dark } => write!(f, "light-dark({light}, {dark})"),
            Self::List { separator, items } => {
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        f.write_str(separator)?;
                    }

                    item.fmt(f)?;
                }

                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Expression;

    fn text(css: &str) -> Expression {
        Expression::Text(css.to_owned())
    }

    fn color(css: &str) -> Expression {
        Expression::Color(css.to_owned())
    }

    fn var(name: &str, value: Expression) -> Expression {
        Expression::Reference {
            css: format!("var({name})"),
            value: Box::new(value),
        }
    }

    /// The two values combined, as CSS.
    fn combined(light: Expression, dark: Expression) -> Option<String> {
        light.light_dark(dark).map(|value| value.to_string())
    }

    #[test]
    fn writes_light_dark_only_for_colors_that_differ() {
        let written = |light, dark| combined(light, dark).expect("the colors can be combined");

        assert_eq!(written(color("red"), color("red")), "red");

        assert_eq!(
            written(color("red"), color("blue")),
            "light-dark(red, blue)"
        );

        assert_eq!(
            written(var("--a", color("red")), color("blue")),
            "light-dark(var(--a), blue)"
        );

        // The variable has a value for each theme, so it is enough on its own.
        assert_eq!(
            written(var("--a", color("red")), var("--a", color("blue"))),
            "var(--a)"
        );
    }

    #[test]
    fn combines_references_that_lead_to_the_same_value() {
        assert_eq!(
            combined(var("--a", text("1px")), var("--a", text("2px"))),
            Some("var(--a)".to_owned())
        );

        assert_eq!(
            combined(var("--a", text("1px")), var("--b", text("1px"))),
            Some("1px".to_owned())
        );

        assert_eq!(
            combined(var("--a", text("1px")), text("2px")),
            None,
            "the values differ"
        );
    }

    #[test]
    fn combines_each_part_of_a_list_on_its_own() {
        let line = |width, ink| Expression::spaced(vec![width, text("solid"), ink]);
        let hair = || var("--hair", text("1px"));

        // Only the part that differs loses its reference.
        assert_eq!(
            combined(
                Expression::listed(vec![line(hair(), color("red")), line(hair(), color("red"))]),
                Expression::listed(vec![
                    line(text("1px"), color("red")),
                    var("--line", line(text("1px"), color("blue"))),
                ]),
            ),
            Some("1px solid red, 1px solid light-dark(red, blue)".to_owned())
        );

        assert_eq!(
            combined(
                line(hair(), color("red")),
                Expression::spaced(vec![hair(), text("dashed"), color("red")]),
            ),
            None,
            "the style differs"
        );

        assert_eq!(
            combined(
                Expression::listed(vec![text("a")]),
                Expression::listed(vec![text("a"), text("b")]),
            ),
            None,
            "the lengths differ"
        );
    }
}
