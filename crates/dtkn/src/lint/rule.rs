//! The lint rules, by name.

use std::fmt;
use std::str::FromStr;

#[cfg(doc)]
use super::{Contrast, Lints, Pair};
#[cfg(doc)]
use crate::Problem;

/// A lint rule: a check for a likely mistake in a valid document.
///
/// Each rule has a name in kebab-case, which is also the [`Problem::code`] of
/// what it finds.
///
/// ```
/// use dtkn::Rule;
///
/// let rule: Rule = "duplicate-key".parse()?;
///
/// assert_eq!(rule, Rule::DuplicateKey);
/// assert_eq!(rule.to_string(), "duplicate-key");
/// # Ok::<(), dtkn::UnknownRule>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Rule {
    /// `deprecated-reference`: a token refers to one that is deprecated.
    ///
    /// Deprecated tokens may refer to each other.
    DeprecatedReference,

    /// `hex-mismatch`: a color's `hex` code gives a different color from its
    /// components. Colors inside borders, shadows, and gradients are checked
    /// too.
    ///
    /// Outside sRGB, each channel may differ by one, to allow for rounding.
    /// Colors that a hex code can't represent are not checked.
    HexMismatch,

    /// `empty-group`: a group has no tokens or groups in it.
    EmptyGroup,

    /// `case-collision`: two names in the same group differ only in upper and
    /// lower case, such as `Text` and `text`.
    ///
    /// This is valid, but tools that change the case of names can't tell them
    /// apart. The later one is reported.
    CaseCollision,

    /// `duplicate-key`: a key is written twice in the same object. JSON keeps
    /// only the last one.
    DuplicateKey,

    /// `tier-order`: a token refers to one in a later tier.
    ///
    /// Needs [`Lints::tiers`]. A tier that matches no token is also reported,
    /// because it is probably misspelled.
    TierOrder,

    /// `incomplete-context`: in a resolver document, one context has a token
    /// that another context of the same modifier doesn't.
    ///
    /// A token that every combination gets from somewhere else, such as a set,
    /// is not reported. Only [`Resolver::lint`](crate::Resolver::lint) runs
    /// this rule, because it has to compare contexts.
    IncompleteContext,

    /// `raw-value`: a token after the first tier has a value written out
    /// instead of a reference.
    ///
    /// A value with several parts, such as a border, is fine if at least one
    /// part is a reference. Needs [`Lints::tiers`]. Off by default;
    /// [`Lints::run`] turns it on.
    RawValue,

    /// `unused-token`: no token refers to this one.
    ///
    /// The last tier is not checked, because its tokens are used outside the
    /// document. Needs [`Lints::tiers`]. Off by default; [`Lints::run`] turns
    /// it on.
    ///
    /// For a resolver document, use [`Resolver::lint`](crate::Resolver::lint).
    /// It checks each context with the other modifiers at their defaults, so it
    /// may report a token that is used only when two modifiers are changed
    /// together.
    UnusedToken,

    /// `low-contrast`: the two colors of a [`Pair`] are too similar to read, by
    /// the limits in WCAG 2.2.
    ///
    /// Needs [`Lints::low_contrast`]. The colors can be in different color
    /// spaces. If the foreground is partly transparent, it is blended with the
    /// background first. If the background is, the pair is reported, because
    /// what is behind it isn't known.
    LowContrast,
}

impl Rule {
    /// Every rule, in the order the documentation lists them.
    pub const ALL: &[Self] = &[
        Self::DeprecatedReference,
        Self::HexMismatch,
        Self::EmptyGroup,
        Self::CaseCollision,
        Self::DuplicateKey,
        Self::TierOrder,
        Self::IncompleteContext,
        Self::RawValue,
        Self::UnusedToken,
        Self::LowContrast,
    ];

    /// The name of the rule, such as `duplicate-key`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::DeprecatedReference => "deprecated-reference",
            Self::HexMismatch => "hex-mismatch",
            Self::EmptyGroup => "empty-group",
            Self::CaseCollision => "case-collision",
            Self::DuplicateKey => "duplicate-key",
            Self::TierOrder => "tier-order",
            Self::IncompleteContext => "incomplete-context",
            Self::RawValue => "raw-value",
            Self::UnusedToken => "unused-token",
            Self::LowContrast => "low-contrast",
        }
    }

    /// Whether the rule is on by default. `raw-value` and `unused-token` are
    /// not, because many design systems break them on purpose.
    #[must_use]
    pub const fn runs_by_default(self) -> bool {
        !matches!(self, Self::RawValue | Self::UnusedToken)
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Rule {
    type Err = UnknownRule;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .iter()
            .copied()
            .find(|rule| rule.name() == name)
            .ok_or_else(|| UnknownRule { name: name.to_owned() })
    }
}

/// The error for a name that isn't a [`Rule`].
///
/// If the name has underscores or capitals, the message suggests the right
/// spelling. Otherwise, it lists every rule.
///
/// ```
/// assert_eq!(
///     "duplicate_key"
///         .parse::<dtkn::Rule>()
///         .unwrap_err()
///         .to_string(),
///     "unknown rule duplicate_key; did you mean duplicate-key?"
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownRule {
    /// The name as written.
    name: String,
}

impl UnknownRule {
    /// The name that was given.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for UnknownRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let spelled = self.name.replace('_', "-").to_lowercase();

        if let Some(rule) = Rule::ALL.iter().find(|rule| rule.name() == spelled) {
            return write!(f, "unknown rule {}; did you mean {rule}?", self.name);
        }

        let names: Vec<&str> = Rule::ALL.iter().map(|rule| rule.name()).collect();
        let names = listed(&names, "and");

        write!(f, "unknown rule {}; the rules are {names}", self.name)
    }
}

impl std::error::Error for UnknownRule {}

/// Join names for a sentence, such as `a, b, and c`. `conjunction` is `and` or
/// `or`.
pub fn listed(names: &[&str], conjunction: &str) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first, second] => format!("{first} {conjunction} {second}"),
        [rest @ .., last] => format!("{}, {conjunction} {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::Rule;

    #[test]
    fn names_rules_in_kebab_case_and_suggests_the_name_meant() {
        for rule in Rule::ALL {
            assert_eq!(rule.name().parse::<Rule>(), Ok(*rule));
        }

        assert_eq!(
            "Empty_Group".parse::<Rule>().unwrap_err().to_string(),
            "unknown rule Empty_Group; did you mean empty-group?"
        );

        assert_eq!(
            "contrast".parse::<Rule>().unwrap_err().to_string(),
            "unknown rule contrast; the rules are deprecated-reference, hex-mismatch, \
             empty-group, case-collision, duplicate-key, tier-order, incomplete-context, raw-value, \
             unused-token, and low-contrast"
        );
    }
}
