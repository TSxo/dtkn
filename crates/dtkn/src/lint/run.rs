//! Run the rules on a document.

use super::contrast::low_contrast;
use super::document::{case_collisions, deprecated_references, empty_groups, hex_mismatch};
use super::tiers::{candidates, raw_value, referenced, tier_order, unused};
use super::{Lints, Rule};
use crate::error::Problem;
use crate::path::{child, matches};
use crate::pointer::split;
use crate::tree::{Group, Member, PartReference, Token};

/// What [`lint`] is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// A whole token document.
    Document,

    /// One combination of the contexts in a resolver document. `unused-token`
    /// and patterns that match nothing need every combination, so
    /// [`Resolver::lint`](crate::Resolver::lint) checks those.
    Combination,
}

/// Everything the rules find in `tokens`, in the order the tokens and groups
/// are written. The notes have no file or position yet.
pub fn lint(tokens: &Group, lints: &Lints, scope: Scope) -> Vec<Problem> {
    let mut warnings = Vec::new();
    let all = tokens.tokens();

    for (path, token) in &all {
        if lints.runs(Rule::DeprecatedReference) {
            deprecated_references(tokens, path, token, &mut warnings);
        }

        if lints.runs(Rule::HexMismatch) {
            hex_mismatch(path, token, &mut warnings);
        }

        if lints.runs(Rule::TierOrder) {
            tier_order(&lints.tiers, path, token, &mut warnings);
        }

        if lints.runs(Rule::RawValue) {
            raw_value(&lints.tiers, path, token, &mut warnings);
        }
    }

    if lints.runs(Rule::EmptyGroup) {
        empty_groups(tokens, "", &mut warnings);
    }

    if lints.runs(Rule::CaseCollision) {
        case_collisions(tokens, "", &mut warnings);
    }

    if lints.runs(Rule::LowContrast) {
        for pair in &lints.low_contrast.pairs {
            warnings.extend(low_contrast(tokens, pair, lints.low_contrast.wcag));
        }
    }

    if scope == Scope::Document {
        warnings.extend(unmatched(lints, &paths(tokens)));
    }

    if scope == Scope::Document && lints.runs(Rule::UnusedToken) {
        let referenced = referenced(&all);

        warnings.extend(
            candidates(&lints.tiers, &all)
                .filter(|path| !referenced.contains(*path))
                .map(|path| unused(path)),
        );
    }

    lints.keep(warnings)
}

/// The path of every token and group in `group`, in the order written.
pub fn paths(group: &Group) -> Vec<String> {
    fn collect(group: &Group, path: &str, found: &mut Vec<String>) {
        for (name, member) in &group.members {
            let path = child(path, name);
            found.push(path.clone());

            if let Member::Group(inner) = member {
                collect(inner, &path, found);
            }
        }
    }

    let mut found = Vec::new();
    collect(group, "", &mut found);

    found
}

/// A note for each pattern that matches none of `paths`, because it is probably
/// misspelled. Checks the tiers, and the `include` and `exclude` of each rule
/// that runs. A tier is reported under `tier-order`, if that rule runs.
pub fn unmatched(lints: &Lints, paths: &[String]) -> Vec<Problem> {
    let unmatched = |pattern: &String| !paths.iter().any(|path| matches(pattern, path));
    let note = |rule: Rule, message: String| Problem::note("", Vec::new(), rule, message);
    let mut notes = Vec::new();

    if lints.runs(Rule::TierOrder) {
        notes.extend(
            lints
                .tiers
                .iter()
                .filter(|tier| unmatched(tier))
                .map(|tier| note(Rule::TierOrder, format!("the tier {tier} matches no token"))),
        );
    }

    for (kind, patterns) in [("include", &lints.include), ("exclude", &lints.exclude)] {
        for (rule, patterns) in patterns {
            if !lints.runs(*rule) {
                continue;
            }

            notes.extend(
                patterns
                    .iter()
                    .filter(|pattern| unmatched(pattern))
                    .map(|pattern| {
                        note(
                            *rule,
                            format!(
                                "the {kind} pattern {pattern} of {rule} matches no token or group"
                            ),
                        )
                    }),
            );
        }
    }

    notes
}

/// Each token that `token` refers to directly: as its whole value, in a part of
/// it, or through a JSON Pointer. Also gives the place of the reference in the
/// token.
pub(super) fn references(token: &Token) -> impl Iterator<Item = (Vec<String>, &String)> {
    let value = || vec!["$value".to_owned()];
    let whole = token.reference.iter().map(move |target| (value(), target));

    let parts =
        token
            .parts
            .iter()
            .chain(&token.pointers)
            .map(move |PartReference { at, token }| {
                let mut within = value();
                within.extend(split(at).unwrap_or_default());

                (within, token)
            });

    whole.chain(parts)
}

/// Each warning that `lints` finds in `tokens`, as `path: code: message`.
#[cfg(test)]
pub(super) fn warnings_with(tokens: &serde_json::Value, lints: &Lints) -> Vec<String> {
    lint(
        &crate::test_support::document(tokens),
        lints,
        Scope::Document,
    )
    .iter()
    .map(|warning| {
        let code = warning.code().unwrap_or_default();

        format!("{}: {code}: {}", warning.path(), warning.message())
    })
    .collect()
}

/// Each warning that the default rules find in `tokens`.
#[cfg(test)]
pub(super) fn warnings(tokens: &serde_json::Value) -> Vec<String> {
    warnings_with(tokens, &Lints::default())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Lints, Rule, Scope, lint, warnings_with};
    use crate::test_support::document;

    #[test]
    fn runs_every_rule_but_those_allowed() {
        let tokens = document(&json!({ "unused": {} }));

        assert_eq!(lint(&tokens, &Lints::default(), Scope::Document).len(), 1);

        assert_eq!(
            lint(
                &tokens,
                &Lints::default().allow(Rule::EmptyGroup),
                Scope::Document
            ),
            []
        );
    }

    #[test]
    fn warns_of_patterns_that_match_no_token_or_group_of_running_rules() {
        let tokens = json!({ "sys": { "shadow": {}, "n": { "$type": "number", "$value": 1 } } });

        let lints = Lints::default()
            .exclude(Rule::EmptyGroup, ["sys.shadow", "sys.shadw"])
            .include(Rule::RawValue, ["sys.nope"]);

        assert_eq!(
            warnings_with(&tokens, &lints),
            [
                ": empty-group: the exclude pattern sys.shadw of empty-group matches no token or group"
            ]
        );
    }

    #[test]
    fn warns_of_tiers_that_match_no_token() {
        let tokens = json!({ "ref": { "n": { "$type": "number", "$value": 1 } } });
        let lints = Lints::default().tiers(["ref", "sys"]);

        assert_eq!(
            warnings_with(&tokens, &lints),
            [": tier-order: the tier sys matches no token"]
        );

        assert_eq!(
            warnings_with(&tokens, &lints.allow(Rule::TierOrder)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_only_what_a_rules_include_and_exclude_keep() {
        let tokens = json!({ "a": { "x": {}, "y": {} }, "b": { "z": {} } });
        let only = |lints: Lints| warnings_with(&tokens, &lints);

        assert_eq!(
            only(Lints::default().include(Rule::EmptyGroup, ["a"])),
            [
                "a.x: empty-group: has no tokens or groups",
                "a.y: empty-group: has no tokens or groups"
            ]
        );

        assert_eq!(
            only(
                Lints::default()
                    .include(Rule::EmptyGroup, ["a"])
                    .exclude(Rule::EmptyGroup, ["*.y"])
            ),
            ["a.x: empty-group: has no tokens or groups"]
        );

        assert_eq!(
            only(Lints::default().exclude(Rule::DuplicateKey, ["a"])).len(),
            3
        );
    }
}
