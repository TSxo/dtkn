//! Write a whole stylesheet.

use dtkn::Group;

use super::rule::{Rule, TypographyPart, property, rule};
use super::value::{Form, Part};
use crate::Error;

/// How to write a stylesheet. By default, the properties go on `:root`.
///
/// ```
/// use dtkn_export::css::Options;
///
/// let options = Options::default()
///     .selector("[data-theme=dark]")
///     .prefix("ds");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options<'a> {
    /// The selector of the rule. `:root` by default. It can't be empty.
    pub selector: &'a str,

    /// A media query to put the rule in, such as `(prefers-color-scheme:
    /// dark)`.
    pub media: Option<&'a str>,

    /// A prefix for every property name. `ds` gives `--ds-color-text`. It can't
    /// be empty or start with a hyphen.
    pub prefix: Option<&'a str>,
}

impl<'a> Options<'a> {
    /// Set the selector.
    #[must_use]
    pub const fn selector(mut self, selector: &'a str) -> Self {
        self.selector = selector;

        self
    }

    /// Set the media query.
    #[must_use]
    pub const fn media(mut self, media: &'a str) -> Self {
        self.media = Some(media);

        self
    }

    /// Set the prefix.
    #[must_use]
    pub const fn prefix(mut self, prefix: &'a str) -> Self {
        self.prefix = Some(prefix);

        self
    }
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self { selector: ":root", media: None, prefix: None }
    }
}

/// Every part of a type style as its own property, such as
/// `--heading-font-size`, because CSS has no property for a whole type style.
const TYPOGRAPHY: &[TypographyPart] = &[
    ("-font-family", Part::FontFamily),
    ("-font-size", Part::FontSize),
    ("-font-weight", Part::FontWeight),
    ("-letter-spacing", Part::LetterSpacing),
    ("-line-height", Part::LineHeight),
];

/// Write every token in `group` as a CSS custom property, in one rule.
///
/// ```
/// use dtkn_export::css;
///
/// let tokens = dtkn::parse(
///     r#"{
///         "space": {
///             "$type": "dimension",
///             "small": { "$value": { "value": 4, "unit": "px" } }
///         }
///     }"#,
/// )?;
/// let options = css::Options::default().selector("[data-density=compact]");
///
/// assert_eq!(
///     css::stylesheet(&tokens, &options)?,
///     "[data-density=compact] {\n  --space-small: 4px;\n}\n"
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// - [`Error::Collision`]: two tokens would get the same name, such as
///   `space.x-large` and `space-x.large`.
/// - [`Error::EmptySelector`] or [`Error::InvalidPrefix`]: one of the options
///   would give invalid CSS or odd names.
pub fn stylesheet(group: &Group, options: &Options) -> Result<String, Error> {
    write(group, None, options)
}

/// Write a light and a dark theme as one stylesheet. A color that differs
/// becomes `light-dark()`, with the light color first. Everything else is
/// written as [`stylesheet`] writes it.
///
/// Colors inside borders, shadows, and gradients can differ too. Anything else,
/// such as a size, must be the same in both.
///
/// The page must set `color-scheme: light dark`. Without it, browsers always
/// use the light colors.
///
/// Browsers from before May 2024 don't have `light-dark()`. To support them,
/// write each theme with [`stylesheet`].
///
/// ```
/// use dtkn_export::css;
///
/// let theme = |lightness: f64| {
///     dtkn::parse(&format!(
///         r#"{{
///             "paper": {{
///                 "$type": "color",
///                 "$value": {{ "colorSpace": "oklch", "components": [{lightness}, 0, 0] }}
///             }}
///         }}"#
///     ))
/// };
///
/// assert_eq!(
///     css::light_dark(&theme(0.98)?, &theme(0.2)?, &css::Options::default())?,
///     ":root {\n  --paper: light-dark(oklch(0.98 0 0), oklch(0.2 0 0));\n}\n"
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// If keeping every reference would make two colors refer to each other, one is
/// written as its value.
///
/// # Errors
///
/// - [`Error::Mismatched`]: some tokens are in only one of the themes, or
///   differ in more than their colors.
/// - Any error that [`stylesheet`] can give.
pub fn light_dark(light: &Group, dark: &Group, options: &Options) -> Result<String, Error> {
    write(light, Some(dark), options)
}

/// Write a stylesheet for `group`, or for `group` and its dark theme.
fn write(group: &Group, dark: Option<&Group>, options: &Options) -> Result<String, Error> {
    if options.selector.trim().is_empty() {
        return Err(Error::EmptySelector);
    }

    if let Some(prefix) = options.prefix
        && (prefix.is_empty() || prefix.starts_with('-'))
    {
        return Err(Error::InvalidPrefix(prefix.to_owned()));
    }

    let names = |path: &str| Some(property(options.prefix, path));

    let css = rule(
        group,
        dark,
        &Rule {
            selector: options.selector,
            names: &names,
            forms: &|_| Form::Usual,
            typography: TYPOGRAPHY,
        },
    )?;

    let Some(media) = options.media else {
        return Ok(css);
    };

    let mut nested = format!("@media {media} {{\n");

    for line in css.lines() {
        if !line.is_empty() {
            nested.push_str("  ");
        }

        nested.push_str(line);
        nested.push('\n');
    }

    nested.push_str("}\n");

    Ok(nested)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{Options, light_dark, stylesheet};
    use crate::test_support::{color, declarations, parse, px};
    use crate::{Difference, Error, Mismatched};

    /// The declarations for a light and a dark theme, each added to `shared`.
    fn themed(shared: &Json, light: &Json, dark: &Json) -> Result<Vec<String>, Error> {
        let theme = |theme: &Json| {
            let mut document = shared.clone();
            let members = document.as_object_mut().expect("the document is an object");
            members.extend(theme.as_object().expect("the theme is an object").clone());

            parse(&document)
        };

        let css = light_dark(&theme(light), &theme(dark), &Options::default())?;

        Ok(declarations(&css))
    }

    #[test]
    fn rejects_an_empty_selector_and_an_odd_prefix() {
        let group = parse(&json!({ "ink": { "$type": "number", "$value": 1 } }));
        let write = |options: Options| stylesheet(&group, &options);

        assert_eq!(
            write(Options::default().selector(" ")),
            Err(Error::EmptySelector)
        );

        for prefix in ["", "--ds"] {
            assert_eq!(
                write(Options::default().prefix(prefix)),
                Err(Error::InvalidPrefix(prefix.to_owned()))
            );
        }
    }

    #[test]
    fn puts_the_rule_under_a_media_query_when_given_one() {
        let group = parse(&json!({ "ink": { "$type": "number", "$value": 1 } }));
        let dark = Options::default().media("(prefers-color-scheme: dark)");

        let css = stylesheet(&group, &dark).expect("the tokens can be written");

        assert_eq!(
            css,
            "@media (prefers-color-scheme: dark) {\n  :root {\n    --ink: 1;\n  }\n}\n"
        );
    }

    #[test]
    fn writes_colors_that_differ_with_light_dark() {
        let shared = json!({
            "white": color("oklch", &json!([1, 0, 0])),
            "black": color("oklch", &json!([0, 0, 0])),
            "gap": { "$type": "number", "$value": 1 },
        });

        let light = json!({ "paper": { "$value": "{white}" }, "ink": { "$value": "{black}" } });

        let dark = json!({
            "paper": { "$value": "{black}" },
            "ink": color("oklch", &json!([0.9, 0, 0])),
        });

        assert_eq!(
            themed(&shared, &light, &dark).expect("the themes can be written"),
            [
                "--white: oklch(1 0 0);",
                "--black: oklch(0 0 0);",
                "--gap: 1;",
                "--paper: light-dark(var(--white), var(--black));",
                "--ink: light-dark(var(--black), oklch(0.9 0 0));",
            ]
        );
    }

    /// Together, the themes would make `a` lead to `b` and `b` lead to `a`,
    /// which makes both invalid in CSS.
    #[test]
    fn writes_a_value_where_two_themes_would_make_a_circle() {
        let white = color("oklch", &json!([1, 0, 0]));
        let black = color("oklch", &json!([0, 0, 0]));

        let light = json!({
            "a": { "$value": "{link}" },
            "link": { "$value": "{b}" },
            "b": white,
            "text": { "$value": "{a}" },
        });

        let dark = json!({
            "a": black,
            "link": { "$value": "{b}" },
            "b": { "$value": "{a}" },
            "text": { "$value": "{b}" },
        });

        assert_eq!(
            themed(&json!({}), &light, &dark).expect("the themes can be written"),
            [
                "--a: light-dark(oklch(1 0 0), oklch(0 0 0));",
                "--link: var(--b);",
                "--b: light-dark(oklch(1 0 0), var(--a));",
                "--text: light-dark(var(--a), var(--b));",
            ]
        );
    }

    #[test]
    fn writes_light_dark_inside_composite_values() {
        let shared = json!({
            "white": color("oklch", &json!([1, 0, 0])),
            "black": color("oklch", &json!([0, 0, 0])),
            "hair": { "$type": "dimension", "$value": px(1.0) },
        });

        let theme = |ink: &str, width: Json| {
            let layer = |color: &str| json!({ "color": color, "offsetX": px(0.0), "offsetY": "{hair}", "blur": px(2.0), "spread": px(0.0) });

            json!({
                "line": {
                    "$type": "border",
                    "$value": { "color": ink, "width": width, "style": "solid" },
                },
                "lift": { "$type": "shadow", "$value": [layer("{black}"), layer(ink)] },
                "fade": {
                    "$type": "gradient",
                    "$value": [{ "color": ink, "position": 0 }, { "color": "{white}", "position": 1 }],
                },
                "raised": { "$value": "{lift}" },
            })
        };

        let written = [
            "--lift: 0px var(--hair) 2px 0px var(--black), \
             0px var(--hair) 2px 0px light-dark(var(--black), var(--white));",
            "--fade: light-dark(var(--black), var(--white)) 0%, var(--white) 100%;",
            "--raised: var(--lift);",
        ];

        let css = themed(
            &shared,
            &theme("{black}", json!("{hair}")),
            &theme("{white}", json!("{hair}")),
        )
        .expect("the themes can be written");

        assert_eq!(
            css[3],
            "--line: var(--hair) solid light-dark(var(--black), var(--white));"
        );

        assert_eq!(css[4..], written);

        // The widths are written differently, but are the same.
        let css = themed(
            &shared,
            &theme("{black}", json!("{hair}")),
            &theme("{white}", px(1.0)),
        )
        .expect("the themes can be written");

        assert_eq!(
            css[3],
            "--line: 1px solid light-dark(var(--black), var(--white));"
        );

        assert_eq!(css[4..], written);
    }

    #[test]
    fn rejects_themes_that_differ_in_more_than_color() {
        let border = |width: f64| {
            json!({
                "$type": "border",
                "$value": {
                    "color": { "colorSpace": "srgb", "components": [0, 0, 0] },
                    "width": px(width),
                    "style": "solid",
                },
            })
        };

        let light = json!({
            "gap": { "$type": "dimension", "$value": px(4.0) },
            "line": border(1.0),
            "glow": { "$type": "number", "$value": 1 },
            "same": { "$type": "number", "$value": 1 },
        });

        let dark = json!({
            "gap": { "$type": "dimension", "$value": px(8.0) },
            "line": border(2.0),
            "same": { "$type": "number", "$value": 1 },
            "haze": { "$type": "number", "$value": 1 },
        });

        let mismatched = |path: &str, difference| Mismatched { path: path.to_owned(), difference };

        assert_eq!(
            themed(&json!({}), &light, &dark),
            Err(Error::Mismatched(vec![
                mismatched("gap", Difference::NotOnlyColors),
                mismatched("line", Difference::NotOnlyColors),
                mismatched("glow", Difference::OnlyLight),
                mismatched("haze", Difference::OnlyDark),
            ]))
        );
    }
}
