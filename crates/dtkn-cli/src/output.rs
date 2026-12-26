//! Write tokens as a list for people, or in one of the formats of
//! [`dtkn_export`].

use std::fmt::Write as _;

use dtkn::{Group, PartReference};
use dtkn_export::js::Language;
use dtkn_export::tailwind::{self, Namespace};
use dtkn_export::{Error, css, js, json};

use crate::failure::Failure;
use crate::select::select;

/// The format to write tokens in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// CSS custom properties.
    Css,

    /// A Tailwind CSS v4 theme.
    Tailwind,

    /// A JavaScript module.
    Js,

    /// A TypeScript module, with exact types.
    Ts,

    /// A flat JSON object of paths and values.
    Json,

    /// A DTCG document, with every reference replaced.
    Dtcg,
}

/// Options that apply only to some formats.
#[derive(Debug, Default)]
pub struct Options {
    /// For CSS, the selector to use; `:root` by default.
    pub selector: Option<String>,

    /// For CSS, a media query to put the rule in.
    pub media: Option<String>,

    /// For CSS, a prefix for every property name.
    pub prefix: Option<String>,

    /// For Tailwind, the group to put in each namespace.
    pub namespaces: Vec<Namespace>,

    /// Write only the tokens that match these patterns, such as `color` or
    /// `palette.*.500`.
    pub include: Vec<String>,

    /// Leave out the tokens that match these patterns.
    pub exclude: Vec<String>,
}

impl Options {
    /// Check that the options fit `format`, and that Tailwind has namespaces.
    /// `dark` says whether there is a dark theme to write in the same file.
    ///
    /// # Errors
    ///
    /// Fails if an option doesn't apply, and says which.
    pub fn check(&self, format: Format, dark: bool) -> Result<(), String> {
        let css = self.selector.is_some() || self.media.is_some() || self.prefix.is_some();

        if css && format != Format::Css {
            Err("a selector, a media query, and a prefix are only for CSS".to_owned())
        } else if !self.namespaces.is_empty() && format != Format::Tailwind {
            Err("namespaces are only for Tailwind".to_owned())
        } else if self.namespaces.is_empty() && format == Format::Tailwind {
            Err(
                "Tailwind needs to know which group goes in each namespace, such as spacing=space"
                    .to_owned(),
            )
        } else if dark && !matches!(format, Format::Css | Format::Tailwind) {
            Err("only CSS and Tailwind can have a light and a dark context in one file".to_owned())
        } else {
            Ok(())
        }
    }
}

/// Write `group` in `format`. If there is a dark theme, `group` is the light
/// one, and each color that differs becomes `light-dark()`.
///
/// # Errors
///
/// Fails if the options don't fit the format, if a pattern matches no token, or
/// if the tokens can't be written in this format. For example, two tokens could
/// get the same CSS property.
pub fn render(
    group: &Group,
    dark: Option<&Group>,
    format: Format,
    options: &Options,
) -> Result<String, Failure> {
    options
        .check(format, dark.is_some())
        .map_err(Failure::Usage)?;

    let select = |tokens, theme| {
        select(tokens, &options.include, &options.exclude).map_err(|error| {
            Failure::Usage(match dark {
                Some(_) => format!("in the {theme} theme, {error}"),
                None => error,
            })
        })
    };
    let selected = select(group, "light")?;

    // Tailwind's own message would say that the group doesn't exist. Here it
    // does, but `include` and `exclude` leave it out.
    if let Some(Namespace { name, group, .. }) = options.namespaces.iter().find(|namespace| {
        group.group(&namespace.group).is_some() && selected.group(&namespace.group).is_none()
    }) {
        return Err(Failure::Usage(format!(
            "include and exclude leave nothing in {group}, which goes in the namespace {name}"
        )));
    }

    let group = &selected;
    let dark = dark.map(|dark| select(dark, "dark")).transpose()?;

    match format {
        Format::Css => {
            let mut css = css::Options::default();
            css.selector = options.selector.as_deref().unwrap_or(css.selector);
            css.media = options.media.as_deref();
            css.prefix = options.prefix.as_deref();

            dark.map_or_else(
                || css::stylesheet(group, &css),
                |dark| css::light_dark(group, &dark, &css),
            )
            .map_err(unwritable)
        }
        Format::Tailwind => dark
            .map_or_else(
                || tailwind::theme(group, &options.namespaces),
                |dark| tailwind::light_dark(group, &dark, &options.namespaces),
            )
            .map_err(unwritable),
        Format::Js => Ok(js::module(group, Language::JavaScript)),
        Format::Ts => Ok(js::module(group, Language::TypeScript)),
        Format::Json => Ok(json::flat(group)),
        Format::Dtcg => Ok(json::document(group)),
    }
}

/// The failure for an error from an exporter. Some are mistakes in the options,
/// and the others are about the tokens.
fn unwritable(error: Error) -> Failure {
    match error {
        Error::EmptySelector | Error::InvalidPrefix(_) | Error::InvalidNamespace(_) => {
            Failure::Usage(error.to_string())
        }
        error => Failure::Unwritable(error),
    }
}

/// Read a Tailwind namespace and its group, such as `spacing=space`.
///
/// # Errors
///
/// Fails if the text doesn't have this form.
pub fn namespace(text: &str) -> Result<Namespace, String> {
    match text.split_once('=') {
        Some((name, group)) if tailwind::is_namespace(name) && !group.is_empty() => {
            Ok(Namespace::new(name, group))
        }
        _ => Err(format!(
            "{text} is not namespace=group, such as spacing=space; a namespace has only \
             lowercase letters, digits, and hyphens"
        )),
    }
}

/// A table with the path, type, and value of every token. If the value or part
/// of it is a reference, the line ends with the token it comes from, such as
/// `from {palette.gray.900} at /color`.
pub fn list(group: &Group) -> String {
    let rows: Vec<[String; 3]> = group
        .tokens()
        .into_iter()
        .map(|(path, token)| {
            let mut value = compact(&token.value);

            if let Some(target) = &token.reference {
                let _ = write!(value, "  from {{{target}}}");
            }

            if !token.parts.is_empty() {
                let parts: Vec<String> = token
                    .parts
                    .iter()
                    .map(|PartReference { at, token }| format!("{{{token}}} at {at}"))
                    .collect();

                let _ = write!(value, "  from {}", parts.join(", "));
            }

            [path, token.kind().name().to_owned(), value]
        })
        .collect();

    let width = |column: usize| rows.iter().map(|row| row[column].chars().count()).max();
    let (path, kind) = (width(0).unwrap_or(0), width(1).unwrap_or(0));
    let mut text = String::new();

    for [path_text, kind_text, value] in &rows {
        let _ = writeln!(text, "{path_text:path$}  {kind_text:kind$}  {value}");
    }

    text
}

/// Write a value as JSON on one line. This cannot fail, because the numbers in
/// a value are always finite.
fn compact(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("values convert to JSON")
}

#[cfg(test)]
mod tests {
    use super::{Format, Namespace, Options, namespace, render};
    use crate::failure::Failure;

    #[test]
    fn says_when_the_selection_empties_the_group_of_a_namespace() {
        let group = dtkn::parse(
            r#"{ "c": { "$type": "number", "a": { "$value": 1 } }, "s": { "$type": "number", "b": { "$value": 2 } } }"#,
        )
        .expect("the document is valid");

        let options = Options {
            namespaces: vec![Namespace::new("color", "c")],
            include: vec!["s".to_owned()],
            ..Options::default()
        };

        let rendered = render(&group, None, Format::Tailwind, &options);

        let Err(Failure::Usage(message)) = rendered else {
            panic!("fails as a usage error");
        };

        assert_eq!(
            message,
            "include and exclude leave nothing in c, which goes in the namespace color"
        );
    }

    #[test]
    fn reads_a_namespace_and_its_group() {
        assert_eq!(
            namespace("font-weight=type.weight"),
            Ok(Namespace::new("font-weight", "type.weight"))
        );

        assert!(namespace("Spacing=space").is_err());
        assert!(namespace("spacing=").is_err());
    }
}
