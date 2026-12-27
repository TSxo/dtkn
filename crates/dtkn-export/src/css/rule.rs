//! Write one rule: a selector, and a custom property for each token.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use dtkn::{Group, Token, Value};

use super::expression::Expression;
use super::value::{Form, Part, Writer, escape_control};
use crate::{Difference, Error, Mismatched};

/// How to write one rule of custom properties.
pub struct Rule<'a> {
    /// What goes before the braces, such as `:root` or `@theme`.
    pub selector: &'a str,

    /// Gives the property name for the path of a token, such as `--color-text`,
    /// or `None` to leave the token out. A reference to a token that is left
    /// out is written as its value.
    pub names: &'a dyn Fn(&str) -> Option<String>,

    /// Gives the form to write the token at a path in.
    pub forms: &'a dyn Fn(&str) -> Form,

    /// The properties that a type style becomes, and the end of each name.
    pub typography: &'a [TypographyPart],
}

/// One property of a type style: the end of its name, and the part it has.
pub type TypographyPart = (&'static str, Part);

/// A property and its value.
type Declaration = (String, Expression);

/// A token that is ready to write.
struct Written {
    /// The token's path.
    path: String,

    /// Tokens with the same block are written together. See [`block`].
    block: String,

    /// The token's properties.
    declarations: Vec<Declaration>,
}

/// Write one rule with a custom property for every token that `rule` has a name
/// for, in the order written. A blank line goes between groups, and around each
/// type style. If there is a dark theme, colors that differ in it become
/// `light-dark()`.
///
/// # Errors
///
/// - [`Error::Mismatched`]: some tokens are in only one of the themes, or
///   differ in more than their colors.
/// - [`Error::Collision`]: two tokens would get the same property.
pub fn rule(group: &Group, dark: Option<&Group>, rule: &Rule) -> Result<String, Error> {
    let mut written = Vec::new();
    let mut mismatched = Vec::new();

    for (path, token) in group.tokens() {
        let Some(name) = (rule.names)(&path) else {
            continue;
        };

        let declarations = match dark {
            None => declarations(&path, &name, token, rule),
            Some(dark) => match themed(&path, &name, token, dark.token(&path), rule) {
                Ok(declarations) => declarations,
                Err(difference) => {
                    mismatched.push(Mismatched { path, difference });
                    continue;
                }
            },
        };

        let block = block(&path, token).to_owned();

        written.push(Written { path, block, declarations });
    }

    let only_dark = dark
        .map(Group::tokens)
        .unwrap_or_default()
        .into_iter()
        .filter(|(path, _)| (rule.names)(path).is_some() && group.token(path).is_none())
        .map(|(path, _)| Mismatched { path, difference: Difference::OnlyDark });

    mismatched.extend(only_dark);

    if !mismatched.is_empty() {
        return Err(Error::Mismatched(mismatched));
    }

    if dark.is_some() {
        break_circles(&mut written);
    }

    let mut css = format!("{} {{\n", rule.selector);
    let mut declared = HashMap::new();
    let mut previous = None;

    for Written { path, block, declarations } in written {
        if previous.as_ref().is_some_and(|previous| *previous != block) {
            css.push('\n');
        }

        previous = Some(block);

        for (name, value) in declarations {
            if let Some(first) = declared.insert(name.clone(), path.clone()) {
                return Err(Error::Collision { first, second: path, property: name });
            }

            // Writing to a `String` cannot fail.
            let _ = writeln!(css, "  {name}: {value};");
        }
    }

    css.push_str("}\n");

    Ok(css)
}

/// Write a color's value where a reference would lead back to the color itself.
///
/// Neither theme has such a circle, but the two combined can. For example, `a`
/// may refer to `b` in the light theme, and `b` to `a` in the dark one. CSS
/// ignores both properties then, even though each theme uses only one of the
/// references.
fn break_circles(written: &mut [Written]) {
    // Only colors differ between themes, and a color refers only to colors.
    let mut references: HashMap<String, Vec<String>> = written
        .iter()
        .flat_map(|token| &token.declarations)
        .map(|(name, value)| {
            let found = value.references().into_iter().map(str::to_owned).collect();

            (format!("var({name})"), found)
        })
        .collect();

    for (name, value) in written.iter_mut().flat_map(|token| &mut token.declarations) {
        // A reference that both themes have can't make a circle on its own.
        let Expression::LightDark { light, dark } = value else {
            continue;
        };

        let own = format!("var({name})");

        for color in [light, dark] {
            if let Expression::Reference { css, value } = &**color
                && leads_to(&references, css, &own)
            {
                let value = value.clone();
                *color = value;
            }
        }

        let kept = value.references().into_iter().map(str::to_owned).collect();

        references.insert(own, kept);
    }
}

/// Whether following `references` from `start` leads to `target`.
fn leads_to(references: &HashMap<String, Vec<String>>, start: &str, target: &str) -> bool {
    let mut seen = HashSet::new();
    let mut next = vec![start];

    while let Some(at) = next.pop() {
        if at == target {
            return true;
        }

        if seen.insert(at) {
            next.extend(references.get(at).into_iter().flatten().map(String::as_str));
        }
    }

    false
}

/// The path that decides which tokens are written together, without a blank
/// line between them. This is the path of the token's group. A type style has
/// its own path instead, because it becomes several properties.
fn block<'a>(path: &'a str, token: &Token) -> &'a str {
    if matches!(token.value, Value::Typography(_)) {
        return path;
    }

    path.rsplit_once('.').map_or("", |(group, _)| group)
}

/// The properties for the token at `path`, with their values. A type style has
/// several, and any other token has one.
fn declarations(path: &str, name: &str, token: &Token, rule: &Rule) -> Vec<Declaration> {
    let writer = Writer {
        token,
        form: (rule.forms)(path),
        names: rule.names,
        forms: rule.forms,
    };

    if let Value::Typography(typography) = &token.value {
        rule.typography
            .iter()
            .map(|&(suffix, part)| {
                (
                    format!("{name}{suffix}"),
                    writer.typography(typography, part, suffix),
                )
            })
            .collect()
    } else {
        vec![(name.to_owned(), writer.value())]
    }
}

/// The properties for the token at `path` in a light and a dark theme.
///
/// # Errors
///
/// Says how the two versions differ, if `light-dark()` can't write them.
fn themed(
    path: &str,
    name: &str,
    light: &Token,
    dark: Option<&Token>,
    rule: &Rule,
) -> Result<Vec<Declaration>, Difference> {
    let dark = dark.ok_or(Difference::OnlyLight)?;

    // Tokens of the same type have the same properties, in the same order.
    if light.kind() != dark.kind() {
        return Err(Difference::NotOnlyColors);
    }

    declarations(path, name, light, rule)
        .into_iter()
        .zip(declarations(path, name, dark, rule))
        .map(|((name, light), (_, dark))| Some((name, light.light_dark(dark)?)))
        .collect::<Option<_>>()
        .ok_or(Difference::NotOnlyColors)
}

/// The property name for a token's path.
#[must_use]
pub fn property(prefix: Option<&str>, path: &str) -> String {
    let mut name = String::from("--");

    let segments = prefix
        .into_iter()
        .chain(path.split('.').filter(|segment| *segment != "$root"));

    for (index, segment) in segments.enumerate() {
        if index > 0 {
            name.push('-');
        }

        escape(segment, &mut name);
    }

    name
}

/// Add a name to a CSS identifier. Characters that an identifier cannot have,
/// such as spaces and slashes, are escaped.
fn escape(segment: &str, into: &mut String) {
    for character in segment.chars() {
        if character.is_control() {
            into.push_str(&escape_control(character));
            continue;
        }

        let plain = character.is_ascii_alphanumeric() || matches!(character, '-' | '_');

        if !plain && character.is_ascii() {
            into.push('\\');
        }

        into.push(character);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Error;
    use crate::css::{Options, stylesheet};
    use crate::test_support::{declarations, parse};

    #[test]
    fn names_properties_by_path() {
        let group = parse(&json!({
            "color": {
                "$type": "number",
                "accent": { "$root": { "$value": 1 }, "muted": { "$value": 2 } },
                "on surface/2": { "$value": 3 },
                "two\nlines": { "$value": 4 },
            },
        }));

        let css = |options: &Options| {
            declarations(&stylesheet(&group, options).expect("the tokens can be written"))
        };

        assert_eq!(
            css(&Options::default()),
            [
                "--color-accent: 1;",
                "--color-accent-muted: 2;",
                "--color-on\\ surface\\/2: 3;",
                "--color-two\\a lines: 4;"
            ]
        );

        assert_eq!(
            css(&Options::default().prefix("ds"))[0],
            "--ds-color-accent: 1;"
        );
    }

    #[test]
    fn puts_a_blank_line_between_groups() {
        let style = json!({
            "fontFamily": "Inter",
            "fontSize": { "value": 16, "unit": "px" },
            "fontWeight": 400,
            "letterSpacing": { "value": 0, "unit": "px" },
            "lineHeight": 1.5,
        });

        let document = json!({
            "ink": { "$type": "number", "$value": 1 },
            "space": {
                "$type": "number",
                "small": { "$value": 2 },
                "inset": { "$root": { "$value": 3 }, "wide": { "$value": 4 } },
                "large": { "$value": 5 },
            },
            "type": {
                "body": { "$type": "typography", "$value": style },
                "lead": { "$value": "{type.body}" },
                "scale": { "$type": "number", "$value": 6 },
            },
        });

        let group = parse(&document);
        let dark = Options::default().media("(prefers-color-scheme: dark)");

        let plain = stylesheet(&group, &Options::default()).expect("the tokens can be written");
        let nested = stylesheet(&group, &dark).expect("the tokens can be written");

        assert_eq!(
            plain,
            r#":root {
  --ink: 1;

  --space-small: 2;

  --space-inset: 3;
  --space-inset-wide: 4;

  --space-large: 5;

  --type-body-font-family: "Inter";
  --type-body-font-size: 16px;
  --type-body-font-weight: 400;
  --type-body-letter-spacing: 0px;
  --type-body-line-height: 1.5;

  --type-lead-font-family: var(--type-body-font-family);
  --type-lead-font-size: var(--type-body-font-size);
  --type-lead-font-weight: var(--type-body-font-weight);
  --type-lead-letter-spacing: var(--type-body-letter-spacing);
  --type-lead-line-height: var(--type-body-line-height);

  --type-scale: 6;
}
"#
        );

        assert!(
            nested.contains("    --ink: 1;\n\n    --space-small: 2;\n"),
            "{nested}"
        );

        assert!(
            nested.lines().all(|line| line == line.trim_end()),
            "{nested}"
        );
    }

    #[test]
    fn rejects_tokens_that_share_a_property() {
        let document = json!({
            "$type": "number",
            "space": { "x-large": { "$value": 1 } },
            "space-x": { "large": { "$value": 2 } },
        });

        let group = parse(&document);

        assert_eq!(
            stylesheet(&group, &Options::default()),
            Err(Error::Collision {
                first: "space.x-large".to_owned(),
                second: "space-x.large".to_owned(),
                property: "--space-x-large".to_owned(),
            })
        );
    }
}
