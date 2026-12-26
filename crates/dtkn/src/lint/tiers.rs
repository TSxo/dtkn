//! Rules about the layers of a design system: `tier-order`, `raw-value`, and
//! `unused-token`.

use std::collections::BTreeSet;

use super::{Rule, references};
use crate::error::Problem;
use crate::path::matches;
use crate::tree::Token;

/// Every token that another token refers to directly.
pub fn referenced(tokens: &[(String, &Token)]) -> BTreeSet<String> {
    tokens
        .iter()
        .flat_map(|(_, token)| references(token).map(|(_, target)| target.clone()))
        .collect()
}

/// The tokens that `unused-token` checks: those in every tier except the last.
pub fn candidates<'a>(
    tiers: &'a [String],
    tokens: &'a [(String, &Token)],
) -> impl Iterator<Item = &'a String> {
    tokens
        .iter()
        .map(|(path, _)| path)
        .filter(|path| tier(tiers, path).is_some_and(|own| own + 1 < tiers.len()))
}

/// A note that no token refers to the one at `path`.
pub fn unused(path: &str) -> Problem {
    Problem::note(
        path,
        Vec::new(),
        Rule::UnusedToken,
        "is not referred to by any token".to_owned(),
    )
}

/// The position of a token's tier in `tiers`.
pub(super) fn tier(tiers: &[String], path: &str) -> Option<usize> {
    tiers.iter().position(|tier| matches(tier, path))
}

/// Find a token that refers to one in a later tier. A basic color, for example,
/// should not depend on a color that changes with the theme.
pub(super) fn tier_order(tiers: &[String], path: &str, token: &Token, warnings: &mut Vec<Problem>) {
    let Some(own) = tier(tiers, path) else {
        return;
    };

    for (at, target) in references(token) {
        let Some(later) = tier(tiers, target).filter(|later| *later > own) else {
            continue;
        };

        warnings.push(Problem::note(
            path,
            at,
            Rule::TierOrder,
            format!(
                "is in the {} tier but refers to {target}, in the later {} tier",
                tiers[own], tiers[later]
            ),
        ));
    }
}

/// Find a value written out in a token after the first tier. These tokens
/// should choose from the earlier ones.
pub(super) fn raw_value(tiers: &[String], path: &str, token: &Token, warnings: &mut Vec<Problem>) {
    let Some(own) = tier(tiers, path).filter(|own| *own > 0) else {
        return;
    };

    if token.reference.is_none() && token.parts.is_empty() && token.pointers.is_empty() {
        warnings.push(Problem::note(
            path,
            vec!["$value".to_owned()],
            Rule::RawValue,
            format!(
                "is in the {} tier but holds a value of its own, not a reference to a token",
                tiers[own]
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::lint::run::{warnings, warnings_with};
    use crate::lint::{Lints, Rule};
    use crate::test_support::{black, px};

    #[test]
    fn warns_of_references_to_later_tiers() {
        let tokens = json!({
            "ref": {
                "black": { "$type": "color", "$value": black() },
                "ink": { "$value": "{sys.ink}" },
                "line": { "$type": "border", "$value": { "color": "{sys.ink}", "width": px(1.0), "style": "solid" } },
                "same": { "$value": "{ref.black}" },
            },
            "sys": { "ink": { "$value": "{ref.black}" } },
            "app": { "text": { "$value": "{sys.ink}" } },
        });

        let lints = Lints::default().tiers(["ref", "sys"]);

        assert_eq!(
            warnings_with(&tokens, &lints),
            [
                "ref.ink: tier-order: is in the ref tier but refers to sys.ink, in the later sys tier",
                "ref.line: tier-order: is in the ref tier but refers to sys.ink, in the later sys tier",
            ]
        );

        assert_eq!(warnings(&tokens), Vec::<String>::new());
    }

    #[test]
    fn places_a_reference_to_a_later_tier_at_the_reference() {
        let text = r#"{
  "sys": { "ink": { "$type": "color", "$value": { "colorSpace": "srgb", "components": [0, 0, 0] } } },
  "ref": {
    "line": {
      "$type": "border",
      "$value": { "color": "{sys.ink}", "width": { "value": 1, "unit": "px" }, "style": "solid" }
    }
  }
}"#;

        let options = crate::Options::default()
            .lint(true)
            .lints(Lints::default().tiers(["ref", "sys"]));

        let parsed = crate::parse_with(text, &options).expect("reads");
        let position = parsed.warnings[0].position().expect("is placed");

        assert_eq!((position.line, position.column), (6, 19));
    }

    #[test]
    fn takes_each_token_into_the_first_tier_that_matches_it() {
        let number = json!({ "$type": "number", "$value": 1 });

        let tokens = json!({
            "sys": { "base": number, "button": { "size": { "$value": "{sys.base}" } } },
        });

        let lints = Lints::default().tiers(["sys.*", "sys.button"]);

        assert_eq!(warnings_with(&tokens, &lints), Vec::<String>::new());
    }

    #[test]
    fn warns_of_values_of_their_own_after_the_first_tier_only_when_asked() {
        let tokens = json!({
            "ref": { "black": { "$type": "color", "$value": black() } },
            "sys": {
                "ink": { "$value": "{ref.black}" },
                "paper": { "$type": "color", "$value": black() },
                "line": { "$type": "border", "$value": { "color": "{ref.black}", "width": px(1.0), "style": "solid" } },
            },
            "app": { "gap": { "$type": "dimension", "$value": px(1.0) } },
        });

        let tiers = Lints::default().tiers(["ref", "sys"]);

        assert_eq!(warnings_with(&tokens, &tiers), Vec::<String>::new());

        assert_eq!(
            warnings_with(&tokens, &tiers.run(Rule::RawValue)),
            [
                "sys.paper: raw-value: is in the sys tier but holds a value of its own, not a \
                 reference to a token"
            ]
        );

        assert_eq!(
            warnings_with(&tokens, &Lints::default().run(Rule::RawValue)),
            Vec::<String>::new()
        );
    }

    /// A JSON Pointer to part of a token's value counts as a reference to that
    /// token in every rule.
    #[test]
    fn counts_a_pointer_into_part_of_a_value_as_a_reference() {
        let tokens = json!({
            "ref": {
                "blue": { "$type": "color", "$value": { "colorSpace": "oklch", "components": [0.5, 0.2, 260] } },
                "level": { "$type": "number", "$value": { "$ref": "#/sys/hue/$value" } },
            },
            "sys": {
                "hue": { "$type": "number", "$value": { "$ref": "#/ref/blue/$value/components/2" } },
            },
        });

        let lints = Lints::default()
            .tiers(["ref", "sys"])
            .run(Rule::RawValue)
            .run(Rule::UnusedToken);

        assert_eq!(
            warnings_with(&tokens, &lints),
            [
                "ref.level: tier-order: is in the ref tier but refers to sys.hue, in the later sys \
                 tier",
                "ref.level: unused-token: is not referred to by any token",
            ]
        );
    }

    #[test]
    fn warns_of_tokens_before_the_last_tier_that_nothing_refers_to_only_when_asked() {
        let number = json!({ "$type": "number", "$value": 1 });

        let tokens = json!({
            "ref": { "used": number, "spare": number, "chained": number },
            "sys": { "gap": { "$value": "{ref.used}" }, "alias": { "$value": "{ref.chained}" } },
        });

        let tiers = Lints::default().tiers(["ref", "sys"]);

        assert_eq!(warnings_with(&tokens, &tiers), Vec::<String>::new());

        assert_eq!(
            warnings_with(&tokens, &tiers.run(Rule::UnusedToken)),
            ["ref.spare: unused-token: is not referred to by any token"]
        );

        assert_eq!(
            warnings_with(
                &tokens,
                &Lints::default().tiers(["ref"]).run(Rule::UnusedToken)
            ),
            Vec::<String>::new()
        );
    }
}
