//! Write tokens as a JavaScript or TypeScript module.
//!
//! The module exports an object named `tokens`, nested in the same way as the
//! document. Each token is its final value, so a dimension at `space.small` is
//! `tokens.space.small`, with a `value` and a `unit`. A group's `$root` token
//! keeps its name, as in `tokens.color.accent.$root`.

use dtkn::{Group, Member};
use serde_json::{Map, Value as Json};

/// The language of a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// JavaScript.
    JavaScript,

    /// TypeScript. The object is declared `as const`, so that each value has
    /// its exact type, and the module also exports a `Tokens` type.
    TypeScript,
}

/// Write a module that exports every token in `group`.
///
/// ```
/// use dtkn_export::js::{Language, module};
///
/// let tokens = dtkn::parse(
///     r#"{
///         "space": {
///             "$type": "dimension",
///             "small": { "$value": { "value": 4, "unit": "px" } }
///         }
///     }"#,
/// )?;
///
/// assert_eq!(
///     module(&tokens, Language::JavaScript),
///     r#"export const tokens = {
///   "space": {
///     "small": {
///       "value": 4,
///       "unit": "px"
///     }
///   }
/// };
/// "#
/// );
/// # Ok::<(), dtkn::Error>(())
/// ```
#[must_use]
pub fn module(group: &Group, language: Language) -> String {
    // `#` indents the JSON. It is also JavaScript, except that `__proto__` as a
    // plain key would set the object's prototype. This matches only a whole
    // key, because a quote inside a string comes after a backslash, not a
    // space.
    let object = format!("{:#}", values(group)).replace(" \"__proto__\": ", " [\"__proto__\"]: ");

    match language {
        Language::JavaScript => format!("export const tokens = {object};\n"),
        Language::TypeScript => format!(
            "export const tokens = {object} as const;\n\nexport type Tokens = typeof tokens;\n"
        ),
    }
}

/// The members of a group as JSON, with only the value of each token.
fn values(group: &Group) -> Json {
    let members: Map<String, Json> = group
        .members
        .iter()
        .map(|(name, member)| {
            let value = match member {
                Member::Group(inner) => values(inner),
                Member::Token(token) => {
                    serde_json::to_value(&token.value).expect("values convert to JSON")
                }
            };

            (name.clone(), value)
        })
        .collect();

    Json::Object(members)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Language, module};

    /// As a plain key, `__proto__` would set the prototype, and the token would
    /// be lost.
    #[test]
    fn keeps_tokens_named_proto() {
        let group = dtkn::parse(
            r#"{
                "__proto__": { "$type": "number", "$value": 1 },
                "a": { "__proto__": { "b": { "$type": "number", "$value": 2 } } },
                "c": { "$type": "fontFamily", "$value": " \"__proto__\": x" },
                "d \"__proto__": { "$type": "number", "$value": 3 }
            }"#,
        )
        .expect("the document is valid");

        assert_eq!(
            module(&group, Language::JavaScript),
            r#"export const tokens = {
  ["__proto__"]: 1,
  "a": {
    ["__proto__"]: {
      "b": 2
    }
  },
  "c": " \"__proto__\": x",
  "d \"__proto__": 3
};
"#
        );
    }

    #[test]
    fn exports_values_in_the_shape_of_the_document() {
        let document = json!({
            "space": {
                "$type": "dimension",
                "small": { "$value": { "value": 4, "unit": "px" } },
                "gap": { "$value": "{space.small}" },
            },
            "ratio": { "$root": { "$type": "number", "$value": 1.5 } },
        });

        let group = dtkn::parse(&document.to_string()).expect("the document is valid");

        let small = r#"{
      "value": 4,
      "unit": "px"
    }"#;

        let object = format!(
            "{{\n  \"space\": {{\n    \"small\": {small},\n    \"gap\": {small}\n  }},\n  \
             \"ratio\": {{\n    \"$root\": 1.5\n  }}\n}}"
        );

        assert_eq!(
            module(&group, Language::JavaScript),
            format!("export const tokens = {object};\n")
        );

        assert_eq!(
            module(&group, Language::TypeScript),
            format!(
                "export const tokens = {object} as const;\n\nexport type Tokens = typeof tokens;\n"
            )
        );
    }
}
