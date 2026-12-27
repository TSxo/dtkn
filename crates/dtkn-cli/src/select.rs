//! Choose which tokens to write, with patterns.
//!
//! A pattern is a dotted path. If it names a group, it matches every token in
//! the group, and `*` stands for any one name. For example, `color` and
//! `color.*` both match `color.text.default`, and `palette.*.500` matches step
//! 500 of every palette.

use dtkn::{Group, Member, matches};

/// The tokens that `include` matches, without those that `exclude` matches. If
/// `include` is empty, it matches every token. Groups with nothing left in them
/// are removed.
///
/// A token can refer to one that is left out. CSS and Tailwind still write it
/// as `var()`, and another stylesheet can declare it.
///
/// # Errors
///
/// Fails if a pattern has an empty name or matches no token, because it is
/// probably misspelled. Also fails if no tokens are left.
pub fn select(group: &Group, include: &[String], exclude: &[String]) -> Result<Group, String> {
    if include.is_empty() && exclude.is_empty() {
        return Ok(group.clone());
    }

    let paths: Vec<String> = group.tokens().into_iter().map(|(path, _)| path).collect();

    for pattern in include.iter().chain(exclude) {
        if pattern.split('.').any(str::is_empty) {
            return Err(format!("{pattern} has an empty name"));
        }

        if !paths.iter().any(|path| matches(pattern, path)) {
            return Err(format!("{pattern} matches no token"));
        }
    }

    let keep = |path: &str| {
        let included = include.is_empty() || include.iter().any(|pattern| matches(pattern, path));

        included && !exclude.iter().any(|pattern| matches(pattern, path))
    };

    let selected = prune(group, "", &keep);

    if selected.members.is_empty() {
        return Err("include and exclude leave no token".to_owned());
    }

    Ok(selected)
}

/// A copy of `group` with only the tokens that `keep` accepts, and without
/// empty groups.
fn prune(group: &Group, path: &str, keep: &dyn Fn(&str) -> bool) -> Group {
    let members = group
        .members
        .iter()
        .filter_map(|(name, member)| {
            let path = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}.{name}")
            };

            match member {
                Member::Token(_) => keep(&path).then(|| (name.clone(), member.clone())),
                Member::Group(inner) => {
                    let inner = prune(inner, &path, keep);

                    (!inner.members.is_empty()).then(|| (name.clone(), Member::Group(inner)))
                }
            }
        })
        .collect();

    // Other crates cannot use a struct literal for a `Group`, so its fields are
    // set one by one.
    let mut pruned = Group::default();
    pruned.kind = group.kind;
    pruned.description.clone_from(&group.description);
    pruned.deprecated.clone_from(&group.deprecated);
    pruned.extensions.clone_from(&group.extensions);
    pruned.extends.clone_from(&group.extends);
    pruned.members = members;

    pruned
}

#[cfg(test)]
mod tests {
    use super::select;

    const DOCUMENT: &str = r#"{
  "palette": {
    "$type": "number",
    "blue": { "500": { "$value": 1 }, "600": { "$value": 2 } },
    "red": { "500": { "$value": 3 } }
  },
  "color": {
    "accent": { "$root": { "$value": "{palette.blue.600}" }, "hover": { "$value": 4, "$type": "number" } }
  }
}"#;

    #[test]
    fn keeps_what_is_set_on_a_group() {
        let text = r#"{
  "g": {
    "$type": "number", "$description": "Gaps", "$deprecated": "old", "$extensions": { "a": 1 },
    "keep": { "$value": 1 },
    "drop": { "$value": 2 }
  },
  "h": { "$extends": "{g}" }
}"#;

        let group = dtkn::parse(text).expect("the tokens are valid");

        let mut selected = select(&group, &[], &["*.drop".to_owned()]).expect("the patterns match");

        for (name, member) in &mut selected.members {
            let mut whole = group.group(name).expect("the group exists").clone();
            whole.members.retain(|(name, _)| name == "keep");

            assert_eq!(*member, dtkn::Member::Group(whole));
        }

        assert_eq!(selected.members.len(), 2);
    }

    /// The paths of the selected tokens.
    fn paths(include: &[&str], exclude: &[&str]) -> Result<Vec<String>, String> {
        let group = dtkn::parse(DOCUMENT).expect("the document is valid");

        let owned =
            |patterns: &[&str]| patterns.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();

        let selected = select(&group, &owned(include), &owned(exclude))?;

        Ok(selected
            .tokens()
            .into_iter()
            .map(|(path, _)| path)
            .collect())
    }

    #[test]
    fn keeps_tokens_inside_groups_a_pattern_names() {
        assert_eq!(
            paths(&["color"], &[]),
            Ok(vec![
                "color.accent.$root".to_owned(),
                "color.accent.hover".to_owned()
            ])
        );

        assert_eq!(
            paths(&["palette.*.500"], &[]),
            Ok(vec![
                "palette.blue.500".to_owned(),
                "palette.red.500".to_owned()
            ])
        );

        assert_eq!(
            paths(&[], &["palette", "color.accent.hover"]),
            Ok(vec!["color.accent.$root".to_owned()])
        );
    }

    #[test]
    fn keeps_a_reference_to_a_token_left_out() {
        let group = dtkn::parse(DOCUMENT).expect("the document is valid");

        let selected = select(&group, &["color".to_owned()], &[]).expect("matches");

        assert!(selected.group("palette").is_none());
        let accent = selected.token("color.accent.$root").expect("is kept");
        assert_eq!(accent.reference.as_deref(), Some("palette.blue.600"));
    }

    #[test]
    fn refuses_a_pattern_that_matches_nothing() {
        assert_eq!(
            paths(&["colour"], &[]),
            Err("colour matches no token".to_owned())
        );

        assert_eq!(
            paths(&[], &["palette..500"]),
            Err("palette..500 has an empty name".to_owned())
        );

        assert_eq!(
            paths(&["palette"], &["palette"]),
            Err("include and exclude leave no token".to_owned())
        );
    }
}
