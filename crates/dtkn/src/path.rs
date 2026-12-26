//! Dotted paths, such as `color.accent`, and patterns that match them.

use serde_json::Value as Json;

/// The path in a reference such as `"{color.accent}"`.
pub fn reference(value: &Json) -> Option<&str> {
    let path = value.as_str()?.strip_prefix('{')?.strip_suffix('}')?;
    let plain = !path.is_empty() && !path.contains(['{', '}']);

    plain.then_some(path)
}

/// Join a parent path and a member name.
pub fn child(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

/// The names in a dotted path. For example, `color.accent` has `color` and
/// `accent`. The empty path, which is the document itself, has none.
pub fn names(path: &str) -> Vec<&str> {
    path.split('.').filter(|name| !name.is_empty()).collect()
}

/// Whether `pattern` matches the token or group at `path`.
///
/// A pattern is a dotted path. If it names a group, it matches everything in
/// the group, and `*` stands for any one name. For example, `color` and
/// `color.*` both match `color.text.default`. [`Lints`](crate::Lints) uses
/// patterns, and so does `dtkn.toml`.
///
/// ```
/// assert!(dtkn::matches("color", "color.text.default"));
/// assert!(dtkn::matches("palette.*.500", "palette.blue.500"));
/// assert!(!dtkn::matches("palette.*.500", "palette.blue.600"));
/// assert!(!dtkn::matches("color.text", "color"));
/// ```
#[must_use]
pub fn matches(pattern: &str, path: &str) -> bool {
    let mut names = path.split('.');

    pattern.split('.').all(|wanted| {
        names
            .next()
            .is_some_and(|name| wanted == "*" || wanted == name)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_path_in_a_curly_brace_reference() {
        assert_eq!(reference(&json!("{color.accent}")), Some("color.accent"));
        assert_eq!(reference(&json!("{a{b}")), None);
        assert_eq!(reference(&json!("{}")), None);
        assert_eq!(reference(&json!("color.accent")), None);
        assert_eq!(reference(&json!(4)), None);
    }

    #[test]
    fn joins_and_splits_dotted_paths() {
        assert_eq!(child("", "color"), "color");
        assert_eq!(child("color", "text"), "color.text");
        assert_eq!(names("color.text"), ["color", "text"]);
        assert_eq!(names(""), Vec::<&str>::new());
    }

    #[test]
    fn matches_groups_wildcards_and_whole_names() {
        assert!(matches("color", "color"));
        assert!(matches("color", "color.text.default"));
        assert!(matches("color.*", "color.text"));
        assert!(matches("*.500", "blue.500"));
        assert!(!matches("color", "colors"));
        assert!(!matches("color.*", "color"));
        assert!(!matches("color.text", "color"));
    }
}
