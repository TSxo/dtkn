//! Options for reading a document.

use crate::lint::{Lints, Rule};

/// Options for [`parse_with`](crate::parse_with()) and
/// [`Resolver::resolve_with`](crate::Resolver::resolve_with).
///
/// Everything is off by default, which reads a document exactly as the
/// specification says.
///
/// ```
/// let options = dtkn::Options::default().upgrade(true).lint(true);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// Accept values from drafts before 2025.10, such as `"#0066ff"` for a
    /// color or `"16px"` for a dimension.
    ///
    /// [`Parsed::upgrades`](crate::Parsed::upgrades) lists each one.
    /// [`upgrade()`](crate::upgrade()) says which values are accepted.
    pub upgrade: bool,

    /// The lint rules to run, or `None` for no linting.
    ///
    /// [`Parsed::warnings`](crate::Parsed::warnings) lists what they find.
    /// [`Rule`] describes each rule.
    ///
    /// [`parse_with`](crate::parse_with()) runs every rule except
    /// [`incomplete-context`](Rule::IncompleteContext), which needs a resolver
    /// document. For one of those, use both of these:
    ///
    /// - [`Resolver::resolve_with`](crate::Resolver::resolve_with) checks one
    ///   combination of contexts.
    /// - [`Resolver::lint`](crate::Resolver::lint) runs
    ///   [`incomplete-context`](Rule::IncompleteContext) and
    ///   [`unused-token`](Rule::UnusedToken), which compare contexts.
    pub lints: Option<Lints>,
}

impl Options {
    /// Set whether to accept values from earlier drafts.
    #[must_use]
    pub const fn upgrade(mut self, upgrade: bool) -> Self {
        self.upgrade = upgrade;

        self
    }

    /// Turn linting on or off.
    ///
    /// Turning it on uses the default rules, unless you have already set others
    /// with [`lints`](Self::lints()).
    #[must_use]
    pub fn lint(mut self, lint: bool) -> Self {
        if !lint {
            self.lints = None;
        } else if self.lints.is_none() {
            self.lints = Some(Lints::default());
        }

        self
    }

    /// Turn linting on, with these rules and settings.
    #[must_use]
    pub fn lints(mut self, lints: Lints) -> Self {
        self.lints = Some(lints);

        self
    }

    /// Whether linting is on and `rule` runs. See [`Lints::runs`].
    #[must_use]
    pub fn runs(&self, rule: Rule) -> bool {
        self.lints.as_ref().is_some_and(|lints| lints.runs(rule))
    }
}

#[cfg(test)]
mod tests {
    use super::Options;
    use crate::{Lints, Rule};

    #[test]
    fn lints_only_when_asked() {
        assert_eq!(Options::default().lints, None);
        assert!(!Options::default().runs(Rule::EmptyGroup));
        assert_eq!(Options::default().lint(true).lints, Some(Lints::default()));
        assert!(Options::default().lint(true).runs(Rule::EmptyGroup));
    }

    #[test]
    fn lint_true_keeps_the_rules_set_and_false_clears_them() {
        let tiers = Lints::default().tiers(["ref", "sys"]);

        let kept = Options::default().lints(tiers.clone()).lint(true);
        let cleared = Options::default().lints(tiers.clone()).lint(false);

        assert_eq!(kept.lints, Some(tiers));
        assert_eq!(cleared.lints, None);
    }
}
