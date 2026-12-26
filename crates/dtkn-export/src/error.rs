//! Why tokens cannot be written in a format.

use std::fmt;

use dtkn::Type;

/// Why tokens can't be written in a format, although the document is valid.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Two tokens would get the same CSS property. For example, `space.x-large`
    /// and `space-x.large` both become `--space-x-large`.
    Collision {
        /// The path of the token written first.
        first: String,

        /// The path of the token that would use the same property.
        second: String,

        /// The name of the property.
        property: String,
    },

    /// The selector for a stylesheet is empty.
    EmptySelector,

    /// The prefix for a stylesheet is empty or starts with a hyphen. The
    /// hyphens before it are added for you.
    InvalidPrefix(String),

    /// The name of a Tailwind namespace isn't made of lowercase letters,
    /// digits, and hyphens.
    InvalidNamespace(String),

    /// A Tailwind namespace names a group that doesn't exist.
    MissingGroup {
        /// The namespace, such as `spacing`.
        namespace: String,

        /// The path that was given for the group.
        group: String,
    },

    /// Two Tailwind namespaces name the same group. A token goes in only one.
    RepeatedGroup {
        /// The path of the group, such as `space`.
        group: String,

        /// The two namespaces, such as `spacing` and `radius`.
        namespaces: [String; 2],
    },

    /// Some tokens don't fit their Tailwind namespace.
    Misplaced(Vec<Misplaced>),

    /// Some tokens can't be written with `light-dark()`, because their light
    /// and dark versions differ in more than color.
    Mismatched(Vec<Mismatched>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Collision { first, second, property } => write!(
                f,
                "{first} and {second} would both be written as the CSS property {property}"
            ),
            Self::EmptySelector => f.write_str("the selector is empty"),
            Self::InvalidPrefix(prefix) => write!(
                f,
                "the prefix \"{prefix}\" is empty or starts with a hyphen; write it as in \"ds\", \
                 which gives --ds-color-text"
            ),
            Self::InvalidNamespace(name) => write!(
                f,
                "\"{name}\" is not a namespace, which has lowercase letters, digits, and hyphens"
            ),
            Self::MissingGroup { namespace, group } => write!(
                f,
                "the namespace {namespace} is for the group {group}, but there is no group {group}"
            ),
            Self::RepeatedGroup { group, namespaces: [first, second] } => write!(
                f,
                "the namespaces {first} and {second} are both for the group {group}; a group can \
                 go in only one"
            ),
            Self::Misplaced(tokens) => lines(f, tokens),
            Self::Mismatched(tokens) => lines(f, tokens),
        }
    }
}

/// Write each item on its own line.
fn lines(f: &mut fmt::Formatter<'_>, items: &[impl fmt::Display]) -> fmt::Result {
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            f.write_str("\n")?;
        }

        write!(f, "{item}")?;
    }

    Ok(())
}

impl std::error::Error for Error {}

/// A token that doesn't fit its Tailwind namespace, such as a font family in
/// `color`.
///
/// It can also be a shadow in `drop-shadow` or `text-shadow` that has a spread,
/// is inset, or, for `drop-shadow`, has more than one layer. In `inset-shadow`,
/// it is a shadow that isn't inset.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Misplaced {
    /// The token's path.
    pub path: String,

    /// The token's type.
    pub kind: Type,

    /// The namespace it was put in.
    pub namespace: String,
}

impl fmt::Display for Misplaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { path, kind, namespace } = self;

        // These namespaces hold shadows, but not every kind.
        match (kind, namespace.as_str()) {
            (Type::Shadow, "drop-shadow") => write!(
                f,
                "{path} cannot go in drop-shadow, which takes one shadow without spread or inset"
            ),
            (Type::Shadow, "text-shadow") => write!(
                f,
                "{path} cannot go in text-shadow, which takes shadows without spread or inset"
            ),
            (Type::Shadow, "inset-shadow") => write!(
                f,
                "{path} cannot go in inset-shadow, which takes only inset shadows"
            ),
            _ => write!(f, "{path} is a {kind} token, which {namespace} cannot hold"),
        }
    }
}

/// A token that can't be written with `light-dark()`, because its light and
/// dark versions differ in more than color.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Mismatched {
    /// The token's path.
    pub path: String,

    /// How the two versions differ.
    pub difference: Difference,
}

impl fmt::Display for Mismatched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { path, difference } = self;

        match difference {
            Difference::NotOnlyColors => write!(
                f,
                "{path} differs between light and dark in something other than color, which \
                 light-dark() cannot write"
            ),
            Difference::OnlyLight => write!(f, "{path} has a light value but no dark one"),
            Difference::OnlyDark => write!(f, "{path} has a dark value but no light one"),
        }
    }
}

/// How the light and dark versions of a token differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Difference {
    /// Something other than a color differs, such as a size.
    NotOnlyColors,

    /// The token is only in the light theme.
    OnlyLight,

    /// The token is only in the dark theme.
    OnlyDark,
}

#[cfg(test)]
mod tests {
    use dtkn::Type;

    use super::{Error, Misplaced};

    #[test]
    fn lists_each_misplaced_token_on_its_own_line() {
        let misplaced = |path: &str, kind| Misplaced {
            path: path.to_owned(),
            kind,
            namespace: "color".to_owned(),
        };

        let error = Error::Misplaced(vec![
            misplaced("font.body", Type::FontFamily),
            misplaced("font.size", Type::Dimension),
        ]);

        assert_eq!(
            error.to_string(),
            "font.body is a fontFamily token, which color cannot hold\n\
             font.size is a dimension token, which color cannot hold"
        );
    }
}
