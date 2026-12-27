//! Read a document with [`parse`], or with [`parse_with`] and [`Options`].

use crate::budget::Budget;
use crate::error::{Error, Problem};
use crate::json::{Object, without_mark};
use crate::lint::{self, Rule, repeated_keys};
use crate::options::Options;
use crate::tree::Group;
use crate::{extend, path, resolve, upgrade, walk};

/// Read a token document.
///
/// # Errors
///
/// Fails if the document doesn't follow the specification. For example:
///
/// - a name or a `$` property is invalid
/// - a token has no type
/// - a reference names a token that doesn't exist, forms a circle, or gives the
///   wrong type
/// - a value doesn't fit its type
///
/// The error lists the first problem of every token and group that has one.
/// [`Error`] describes this, and the stages of reading.
///
/// To protect against documents built to use up memory, it also fails if:
///
/// - `$extends` and references would copy more than 500,000 values, or 32 MB of
///   text
/// - a group extends another, which extends another, and so on, more than 200
///   times
/// - a token refers to another, which refers to another, and so on, through
///   more than 100 tokens
///
/// What is written in the document doesn't count toward the first, only copies.
/// The last two count only groups and tokens that are written before the one
/// they name. In the other order, a chain can be longer.
pub fn parse(text: &str) -> Result<Group, Error> {
    parse_with(text, &Options::default()).map(|parsed| parsed.tokens)
}

/// Read a token document as [`parse`] does, with [`Options`] for linting and
/// for accepting values from earlier drafts.
///
/// # Errors
///
/// Fails when [`parse`] does, except for the earlier values that
/// [`Options::upgrade`] accepts.
pub fn parse_with(text: &str, options: &Options) -> Result<Parsed, Error> {
    let text = without_mark(text);

    let document: serde_json::Value =
        serde_json::from_str(text).map_err(|error| Error::syntax(text, &error))?;

    let Some(root) = document.as_object() else {
        return Err(Error::new("", "the document must be a JSON object"));
    };

    let place = |error: Error| error.place_in(text, path::names);

    let mut parsed = read(root, options, lint::Scope::Document)
        .map(|parsed| parsed.placed(&place))
        .map_err(place)?;

    if let Some(lints) = &options.lints
        && lints.runs(Rule::DuplicateKey)
    {
        parsed.warnings.extend(lints.keep(repeated_keys(text, &[])));
    }

    Ok(parsed)
}

/// What [`parse_with`] and
/// [`Resolver::resolve_with`](crate::Resolver::resolve_with) return.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Parsed {
    /// The tokens.
    pub tokens: Group,

    /// Each value converted from an earlier draft, if [`Options::upgrade`] is
    /// on.
    pub upgrades: Vec<Problem>,

    /// What the lint rules found, if [`Options::lints`] is set.
    /// [`Problem::rule`] says which rule found each one.
    pub warnings: Vec<Problem>,
}

impl Parsed {
    /// Find the position of every note with `place`, which does the same for an
    /// error.
    pub(crate) fn placed(self, place: &impl Fn(Error) -> Error) -> Self {
        Self {
            upgrades: Problem::place_all(self.upgrades, place),
            warnings: Problem::place_all(self.warnings, place),
            ..self
        }
    }
}

/// Read a document that is already parsed as JSON. `scope` decides which lint
/// rules run. Problems and notes have no position yet.
pub fn read(root: &Object, options: &Options, scope: lint::Scope) -> Result<Parsed, Error> {
    let (tokens, upgrades) = if options.upgrade {
        let (upgraded, notes) = upgrade::document(root);

        (build(&upgraded)?, notes)
    } else {
        (build(root)?, Vec::new())
    };

    let warnings = options
        .lints
        .as_ref()
        .map_or_else(Vec::new, |lints| lint::lint(&tokens, lints, scope));

    Ok(Parsed { tokens, upgrades, warnings })
}

/// Run the three stages on a document that is already parsed as JSON.
fn build(root: &Object) -> Result<Group, Error> {
    let mut budget = Budget::default();
    let expanded = extend::expand(root, &mut budget)?;

    walk::walk(&expanded)
        .and_then(|draft| resolve::resolve(&draft, &mut budget))
        .map_err(|error| error.without_copies(root))
}

#[cfg(test)]
mod tests {
    use super::{parse, parse_with};
    use crate::test_support::{EARLIER, places};
    use crate::{Lints, Options, Rule, upgrade};

    #[test]
    fn rejects_earlier_drafts_saying_so_at_the_string_at_fault() {
        let error = parse(EARLIER).expect_err("2025.10 writes objects");
        let codes: Vec<_> = error.problems().iter().map(crate::Problem::code).collect();

        assert_eq!(
            places(error.problems()),
            ["2:32: brand", "3:34: gap", "4:48: fade"]
        );

        assert_eq!(codes, [Some("earlier-draft"); 3]);

        assert!(
            error.problems()[0].message().ends_with(
                "; \"#0066ff\" is from a draft before 2025.10; upgrading converts it if the token, or a group around it, has a $type"
            ),
            "{error}"
        );
    }

    /// Some editors on Windows start a file with a byte order mark.
    #[test]
    fn ignores_a_byte_order_mark() {
        let text = "\u{feff}{ \"gap\": { \"$type\": \"number\", \"$value\": true } }";

        let error = parse(text).expect_err("not a number");
        let upgraded = upgrade(&text.replace("true", "1")).expect("reads");

        assert_eq!(places(error.problems()), ["1:31: gap"]);
        assert!(upgraded.text.starts_with('{'));
    }

    #[test]
    fn upgrades_while_reading_noting_each_rewritten_value() {
        let options = Options::default().upgrade(true);

        let parsed = parse_with(EARLIER, &options).expect("upgrades");

        assert_eq!(
            places(&parsed.upgrades),
            ["2:32: brand", "3:34: gap", "4:48: fade"]
        );

        assert_eq!(parsed.warnings, []);

        assert_eq!(
            parsed.tokens,
            parse(&upgrade(EARLIER).expect("is JSON").text).expect("reads")
        );
    }

    #[test]
    fn hints_at_the_string_the_message_is_about() {
        let text = r##"{
  "shadow": {
    "$type": "shadow",
    "$value": {
      "blur": "4px",
      "color": "#000",
      "offsetX": { "value": 0, "unit": "px" },
      "offsetY": { "value": 0, "unit": "px" },
      "spread": { "value": 0, "unit": "px" }
    }
  }
}"##;

        let error = parse(text).expect_err("2025.10 writes objects");
        let problem = &error.problems()[0];

        assert_eq!(places(error.problems()), ["5:7: shadow"]);
        assert!(problem.message().contains("string \"4px\""), "{error}");

        assert!(
            problem
                .message()
                .ends_with("\"4px\" is from a draft before 2025.10; upgrading converts it if the token, or a group around it, has a $type"),
            "{error}"
        );
    }

    #[test]
    fn lints_only_when_asked() {
        let text = r#"{ "unused": {}, "n": { "$type": "number", "$value": 1, "$value": 2 } }"#;

        let quiet = parse_with(text, &Options::default()).expect("reads");
        let linted = parse_with(text, &Options::default().lint(true)).expect("reads");

        assert_eq!(quiet.warnings, []);
        assert_eq!(places(&linted.warnings), ["1:3: unused", "1:43: n"]);
        assert_eq!(linted.warnings[1].code(), Some("duplicate-key"));
        assert_eq!(linted.warnings[1].rule(), Some(Rule::DuplicateKey));
    }

    #[test]
    fn skips_the_rules_allowed() {
        let text = r#"{ "unused": {}, "n": { "$type": "number", "$value": 1, "$value": 2 } }"#;

        let options = Options::default()
            .lint(true)
            .lints(Lints::default().allow(Rule::DuplicateKey));

        let linted = parse_with(text, &options).expect("reads");

        assert_eq!(places(&linted.warnings), ["1:3: unused"]);
    }
}
