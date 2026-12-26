//! Write tokens as a Tailwind CSS v4 theme.
//!
//! Tailwind creates its classes from the CSS variables in an `@theme` block,
//! and the start of each name decides which classes you get. For example,
//! `--color-brand` gives `bg-brand` and `text-brand`, and `--spacing-small`
//! gives `p-small`. Tailwind calls `color` and `spacing` **namespaces**.
//!
//! You say which group of tokens goes in each [`Namespace`]. If the group
//! `space` goes in `spacing`, the token `space.small` becomes
//! `--spacing-small`, and the group's `$root` token becomes `--spacing`.
//!
//! - Tokens in other groups are left out. A reference to one of them is written
//!   as its value.
//! - If a token is in two of the groups, the inner group is used. The same
//!   group can't go in two namespaces.
//! - Each of Tailwind's own namespaces accepts certain types, such as colors in
//!   `color`. A token of another type is an error.
//! - Type styles go in `text`, which sets the size, line height, letter
//!   spacing, and font weight. Tailwind's text classes don't set a font family,
//!   so put font families in `font`.
//! - A namespace that Tailwind doesn't have accepts any type except type
//!   styles.
//! - `breakpoint` and `container` go in media queries and container queries,
//!   which can't read variables. Their references are written as values.
//! - CSS's `drop-shadow()` and `text-shadow` have no spread, so a spread of
//!   zero is left out in those namespaces. Any other spread is an error, and so
//!   is an inset shadow. A token in `drop-shadow` can have only one layer.
//! - `inset-shadow` accepts only inset shadows, because Tailwind doesn't make
//!   them inset for you.
//!
//! Values and blank lines are written in the same way as in [`crate::css`].
//! [`light_dark`] writes a light and a dark theme in one block.

use std::iter;

use dtkn::value::{Shadow, ShadowLayer};
use dtkn::{Group, Token, Type, Value};

use crate::css::{self, Form, Part, Rule, TypographyPart};
use crate::{Error, Misplaced};

/// A Tailwind namespace, and the group of tokens to put in it.
///
/// ```
/// use dtkn_export::tailwind::Namespace;
///
/// let spacing = Namespace::new("spacing", "space");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Namespace {
    /// The name of the namespace, such as `spacing`.
    pub name: String,

    /// The path of the group, such as `space`.
    pub group: String,
}

impl Namespace {
    /// Put the group at the path `group` in the namespace `name`.
    pub fn new(name: impl Into<String>, group: impl Into<String>) -> Self {
        Self { name: name.into(), group: group.into() }
    }
}

/// Tailwind's own namespaces, and the types of token that each accepts.
const NAMESPACES: &[(&str, &[Type])] = &[
    ("color", &[Type::Color]),
    ("font", &[Type::FontFamily]),
    ("text", &[Type::Typography, Type::Dimension]),
    ("font-weight", &[Type::FontWeight]),
    ("tracking", &[Type::Dimension]),
    ("leading", &[Type::Number, Type::Dimension]),
    ("breakpoint", &[Type::Dimension]),
    ("container", &[Type::Dimension]),
    ("spacing", &[Type::Dimension]),
    ("radius", &[Type::Dimension]),
    ("shadow", &[Type::Shadow]),
    ("inset-shadow", &[Type::Shadow]),
    ("drop-shadow", &[Type::Shadow]),
    ("text-shadow", &[Type::Shadow]),
    ("blur", &[Type::Dimension]),
    ("perspective", &[Type::Dimension]),
    ("aspect", &[Type::Number]),
    ("ease", &[Type::CubicBezier]),
];

/// How the tokens in a namespace must be written for Tailwind to use them.
fn form(namespace: &str) -> Form {
    match namespace {
        "breakpoint" | "container" => Form::Resolved,
        "drop-shadow" | "text-shadow" => Form::WithoutSpread,
        _ => Form::Usual,
    }
}

/// The properties that a type style becomes in the `text` namespace.
const TYPOGRAPHY: &[TypographyPart] = &[
    ("", Part::FontSize),
    ("--line-height", Part::LineHeight),
    ("--letter-spacing", Part::LetterSpacing),
    ("--font-weight", Part::FontWeight),
];

/// Write an `@theme` block with the tokens of each namespace's group.
///
/// ```
/// use dtkn_export::tailwind::{Namespace, theme};
///
/// let tokens = dtkn::parse(
///     r#"{
///         "space": {
///             "$type": "dimension",
///             "small": { "$value": { "value": 4, "unit": "px" } }
///         }
///     }"#,
/// )?;
/// let spacing = Namespace::new("spacing", "space");
///
/// assert_eq!(
///     theme(&tokens, &[spacing])?,
///     "@theme {\n  --spacing-small: 4px;\n}\n"
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// - [`Error::InvalidNamespace`]: a namespace has a name that isn't allowed.
///   See [`is_namespace`].
/// - [`Error::MissingGroup`]: a namespace names a group that doesn't exist.
/// - [`Error::RepeatedGroup`]: two namespaces name the same group.
/// - [`Error::Misplaced`]: some tokens don't fit their namespace.
/// - [`Error::Collision`]: two tokens would get the same name.
pub fn theme(group: &Group, namespaces: &[Namespace]) -> Result<String, Error> {
    write(group, None, namespaces)
}

/// Write a light and a dark theme in one `@theme` block. Colors that differ
/// become `light-dark()`, as in [`css::light_dark`], and the page must set the
/// same `color-scheme`.
///
/// ```
/// use dtkn_export::tailwind::{Namespace, light_dark};
///
/// let theme = |lightness: f64| {
///     dtkn::parse(&format!(
///         r#"{{
///             "color": {{
///                 "$type": "color",
///                 "paper": {{
///                     "$value": {{ "colorSpace": "oklch", "components": [{lightness}, 0, 0] }}
///                 }}
///             }}
///         }}"#
///     ))
/// };
/// let color = Namespace::new("color", "color");
///
/// assert_eq!(
///     light_dark(&theme(0.98)?, &theme(0.2)?, &[color])?,
///     "@theme {\n  --color-paper: light-dark(oklch(0.98 0 0), oklch(0.2 0 0));\n}\n"
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// - [`Error::Mismatched`]: some tokens are in only one of the themes, or
///   differ in more than their colors. Tokens that aren't in a namespace aren't
///   compared.
/// - Any error that [`theme`] can give.
pub fn light_dark(light: &Group, dark: &Group, namespaces: &[Namespace]) -> Result<String, Error> {
    write(light, Some(dark), namespaces)
}

/// Write an `@theme` block for `group`, or for `group` and its dark theme.
fn write(group: &Group, dark: Option<&Group>, namespaces: &[Namespace]) -> Result<String, Error> {
    if let Some(invalid) = namespaces
        .iter()
        .find(|namespace| !is_namespace(&namespace.name))
    {
        return Err(Error::InvalidNamespace(invalid.name.clone()));
    }

    if let Some(missing) = namespaces
        .iter()
        .find(|namespace| group.group(&namespace.group).is_none())
    {
        return Err(Error::MissingGroup {
            namespace: missing.name.clone(),
            group: missing.group.clone(),
        });
    }

    for (index, second) in namespaces.iter().enumerate() {
        if let Some(first) = namespaces[..index]
            .iter()
            .find(|first| first.group == second.group)
        {
            return Err(Error::RepeatedGroup {
                group: second.group.clone(),
                namespaces: [first.name.clone(), second.name.clone()],
            });
        }
    }

    // If the token is in several of the groups, use the innermost one.
    let namespace_of = |path: &str| {
        namespaces
            .iter()
            .filter(|namespace| {
                path.strip_prefix(namespace.group.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
            })
            .max_by_key(|namespace| namespace.group.len())
    };

    let mut misplaced = Vec::new();

    for (path, token) in iter::once(group).chain(dark).flat_map(Group::tokens) {
        let Some(namespace) = namespace_of(&path).map(|namespace| namespace.name.clone()) else {
            continue;
        };

        if !fits(&namespace, token) {
            let kind = token.kind();
            let found = Misplaced { path, kind, namespace };

            // The same token can be wrong in both themes.
            if !misplaced.contains(&found) {
                misplaced.push(found);
            }
        }
    }

    if !misplaced.is_empty() {
        return Err(Error::Misplaced(misplaced));
    }

    let names = |path: &str| {
        namespace_of(path)
            .map(|Namespace { name, group }| css::property(Some(name), &path[group.len() + 1..]))
    };

    let forms =
        |path: &str| namespace_of(path).map_or(Form::Usual, |namespace| form(&namespace.name));

    css::rule(
        group,
        dark,
        &Rule {
            selector: "@theme",
            names: &names,
            forms: &forms,
            typography: TYPOGRAPHY,
        },
    )
}

/// Whether a namespace can hold a token.
fn fits(namespace: &str, token: &Token) -> bool {
    let kind = token.kind();
    let known = NAMESPACES.iter().find(|(name, _)| *name == namespace);

    if let Value::Shadow(Shadow(layers)) = &token.value {
        let plain = |layer: &ShadowLayer| layer.spread.value == 0.0 && !layer.inset;

        match namespace {
            // Tailwind puts the whole value in one `drop-shadow()`.
            "drop-shadow" => return layers.len() == 1 && layers.iter().all(plain),
            "text-shadow" => return layers.iter().all(plain),
            "inset-shadow" => return layers.iter().all(|layer| layer.inset),
            _ => {}
        }
    }

    known.map_or(kind != Type::Typography, |(_, kinds)| kinds.contains(&kind))
}

/// Whether `name` can be used as a namespace. It may have only lowercase
/// letters, digits, and hyphens.
#[must_use]
pub fn is_namespace(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use dtkn::Type;
    use serde_json::json;

    use super::{Namespace, light_dark, theme};
    use crate::test_support::{color, declarations, parse, px};
    use crate::{Error, Misplaced};

    fn namespaces(pairs: &[(&str, &str)]) -> Vec<Namespace> {
        pairs
            .iter()
            .map(|&(name, group)| Namespace::new(name, group))
            .collect()
    }

    #[test]
    fn puts_each_group_in_its_namespace() {
        let document = parse(&json!({
            "base": { "$type": "dimension", "unit": { "$value": px(4.0) } },
            "space": {
                "$type": "dimension",
                "small": { "$value": "{base.unit}" },
                "inset": { "$root": { "$value": px(8.0) }, "wide": { "$value": px(16.0) } },
            },
        }));

        let mapping = namespaces(&[("spacing", "space"), ("inset", "space.inset")]);

        let css = theme(&document, &mapping).expect("the theme can be written");

        assert_eq!(
            css,
            "@theme {\n  --spacing-small: 4px;\n\n  --inset: 8px;\n  --inset-wide: 16px;\n}\n"
        );
    }

    #[test]
    fn writes_light_and_dark_colors_in_one_theme() {
        let document = |lightness: f64, gap: f64| {
            parse(&json!({
                "palette": {
                    "$type": "color",
                    "ink": { "$value": { "colorSpace": "oklch", "components": [lightness, 0, 0] } },
                },
                "color": { "text": { "$value": "{palette.ink}" } },
                "space": { "$type": "dimension", "gap": { "$value": px(gap) } },
            }))
        };

        let (light, dark) = (document(0.2, 4.0), document(0.9, 8.0));

        // The palette is in no namespace, so its colors are written as values.
        // The gap differs, but it is in no namespace either.
        assert_eq!(
            light_dark(&light, &dark, &namespaces(&[("color", "color")])),
            Ok(
                "@theme {\n  --color-text: light-dark(oklch(0.2 0 0), oklch(0.9 0 0));\n}\n"
                    .to_owned()
            )
        );

        let error = light_dark(&light, &dark, &namespaces(&[("spacing", "space")]))
            .expect_err("only colors can differ");

        assert_eq!(
            error.to_string(),
            "space.gap differs between light and dark in something other than color, which \
             light-dark() cannot write"
        );
    }

    #[test]
    fn writes_type_styles_as_text_utilities_read_them() {
        let document = parse(&json!({
            "space": { "large": { "$type": "dimension", "$value": px(20.0) } },
            "type": {
                "$type": "typography",
                "heading": {
                    "$value": {
                        "fontFamily": "Inter",
                        "fontSize": "{space.large}",
                        "fontWeight": 600,
                        "letterSpacing": px(0.0),
                        "lineHeight": 1.2,
                    },
                },
            },
        }));

        let mapping = namespaces(&[("text", "type")]);

        let css = theme(&document, &mapping).expect("the theme can be written");

        assert_eq!(
            css.lines().skip(1).collect::<Vec<_>>(),
            [
                "  --text-heading: 20px;",
                "  --text-heading--line-height: 1.2;",
                "  --text-heading--letter-spacing: 0px;",
                "  --text-heading--font-weight: 600;",
                "}",
            ]
        );
    }

    /// Media queries and container queries can't read variables.
    #[test]
    fn writes_breakpoints_and_containers_as_values() {
        let document = parse(&json!({
            "size": { "$type": "dimension", "tablet": { "$value": px(640.0) } },
            "screen": { "small": { "$value": "{size.tablet}" } },
            "box": { "small": { "$value": "{size.tablet}" } },
            "space": { "wide": { "$value": "{size.tablet}" } },
        }));

        let mapping = namespaces(&[
            ("size", "size"),
            ("breakpoint", "screen"),
            ("container", "box"),
            ("spacing", "space"),
        ]);

        let css = theme(&document, &mapping).expect("the theme can be written");

        assert_eq!(
            declarations(&css),
            [
                "--size-tablet: 640px;",
                "--breakpoint-small: 640px;",
                "--container-small: 640px;",
                "--spacing-wide: var(--size-tablet);",
            ]
        );
    }

    /// A shadow, one pixel down.
    fn shadow(spread: f64, inset: bool) -> serde_json::Value {
        json!({
            "color": "{color.ink}", "offsetX": px(0.0), "offsetY": px(1.0),
            "blur": px(2.0), "spread": px(spread), "inset": inset,
        })
    }

    #[test]
    fn writes_drop_shadows_and_text_shadows_without_a_spread() {
        let document = parse(&json!({
            "color": { "ink": color("oklch", &json!([0, 0, 0])) },
            "box": { "$type": "shadow", "low": { "$value": shadow(0.0, false) } },
            "drop": {
                "$type": "shadow",
                "low": { "$value": shadow(0.0, false) },
                "same": { "$value": "{drop.low}" },
                "box": { "$value": "{box.low}" },
            },
            "text": { "$type": "shadow", "two": { "$value": ["{drop.low}", "{box.low}"] } },
        }));

        let mapping = namespaces(&[
            ("color", "color"),
            ("shadow", "box"),
            ("drop-shadow", "drop"),
            ("text-shadow", "text"),
        ]);

        let css = theme(&document, &mapping).expect("the theme can be written");

        assert_eq!(
            declarations(&css),
            [
                "--color-ink: oklch(0 0 0);",
                "--shadow-low: 0px 1px 2px 0px var(--color-ink);",
                "--drop-shadow-low: 0px 1px 2px var(--color-ink);",
                "--drop-shadow-same: var(--drop-shadow-low);",
                // `--shadow-low` has a spread, so it can't be used here.
                "--drop-shadow-box: 0px 1px 2px oklch(0 0 0);",
                "--text-shadow-two: var(--drop-shadow-low), 0px 1px 2px oklch(0 0 0);",
            ]
        );
    }

    #[test]
    fn accepts_only_inset_shadows_in_inset_shadow() {
        let document = parse(&json!({
            "color": { "ink": color("oklch", &json!([0, 0, 0])) },
            "inner": {
                "$type": "shadow",
                "low": { "$value": shadow(1.0, true) },
                "outer": { "$value": shadow(1.0, false) },
                "mixed": { "$value": [shadow(1.0, true), shadow(1.0, false)] },
            },
        }));

        let error = theme(&document, &namespaces(&[("inset-shadow", "inner")]))
            .expect_err("two do not fit");

        assert_eq!(
            error.to_string(),
            "inner.outer cannot go in inset-shadow, which takes only inset shadows\n\
             inner.mixed cannot go in inset-shadow, which takes only inset shadows"
        );
    }

    #[test]
    fn rejects_drop_shadows_that_css_cannot_draw() {
        let document = |spread: f64| {
            parse(&json!({
                "color": { "ink": color("oklch", &json!([0, 0, 0])) },
                "drop": {
                    "$type": "shadow",
                    "wide": { "$value": shadow(spread, false) },
                    "inner": { "$value": shadow(0.0, true) },
                    "two": { "$value": [shadow(0.0, false), shadow(0.0, false)] },
                },
            }))
        };

        let mapping = namespaces(&[("drop-shadow", "drop")]);

        let refused = |path| {
            format!(
                "{path} cannot go in drop-shadow, which takes one shadow without spread or inset"
            )
        };

        let one = theme(&document(3.0), &mapping).expect_err("does not fit");
        let both = light_dark(&document(0.0), &document(3.0), &mapping).expect_err("does not fit");

        assert_eq!(
            one.to_string(),
            ["drop.wide", "drop.inner", "drop.two"]
                .map(refused)
                .join("\n")
        );

        assert_eq!(
            both.to_string(),
            ["drop.inner", "drop.two", "drop.wide"]
                .map(refused)
                .join("\n")
        );
    }

    #[test]
    fn rejects_names_that_are_not_namespaces() {
        let document = parse(&json!({ "size": { "$type": "number", "one": { "$value": 1 } } }));

        for name in ["Bad Name", ""] {
            assert_eq!(
                theme(&document, &namespaces(&[(name, "size")])),
                Err(Error::InvalidNamespace(name.to_owned()))
            );
        }
    }

    #[test]
    fn rejects_a_group_in_two_namespaces() {
        let document = parse(&json!({
            "size": { "$type": "dimension", "small": { "$value": px(4.0) } },
        }));

        let error = theme(
            &document,
            &namespaces(&[("spacing", "size"), ("radius", "size")]),
        )
        .expect_err("a token cannot be in both");

        assert_eq!(
            error.to_string(),
            "the namespaces spacing and radius are both for the group size; a group can go in \
             only one"
        );
    }

    #[test]
    fn rejects_tokens_a_namespace_cannot_hold() {
        let document = parse(&json!({
            "font": {
                "body": { "$type": "fontFamily", "$value": "Inter" },
                "size": { "$type": "dimension", "$value": px(16.0) },
            },
        }));

        let misplaced = theme(&document, &namespaces(&[("color", "font")]));
        let missing = theme(&document, &namespaces(&[("color", "colour")]));

        assert_eq!(
            misplaced,
            Err(Error::Misplaced(vec![
                Misplaced {
                    path: "font.body".to_owned(),
                    kind: Type::FontFamily,
                    namespace: "color".to_owned(),
                },
                Misplaced {
                    path: "font.size".to_owned(),
                    kind: Type::Dimension,
                    namespace: "color".to_owned(),
                },
            ]))
        );

        assert_eq!(
            missing,
            Err(Error::MissingGroup {
                namespace: "color".to_owned(),
                group: "colour".to_owned(),
            })
        );
    }
}
