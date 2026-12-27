//! `dtkn.toml` is read as its JSON Schema describes it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde_json::Value;

use super::Config;
use crate::init;
use crate::output::Format;

/// The JSON Schema for `dtkn.toml`, which editors use.
fn schema() -> Value {
    serde_json::from_str(include_str!("../../dtkn.schema.json")).expect("the schema is JSON")
}

/// The names in the `properties` of a schema.
fn properties(schema: &Value, pointer: &str) -> BTreeSet<String> {
    schema
        .pointer(pointer)
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("the schema has {pointer}"))
        .keys()
        .cloned()
        .collect()
}

/// The names in the `enum` of a schema.
fn variants(schema: &Value, pointer: &str) -> BTreeSet<String> {
    schema
        .pointer(pointer)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the schema has {pointer}"))
        .iter()
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect()
}

/// The names of the fields or variants that serde lists after "expected"
/// when it reads `text`, which has a mistake in it.
fn expected(text: &str) -> BTreeSet<String> {
    let message = toml::from_str::<Config>(text)
        .expect_err("the configuration is refused")
        .message()
        .to_owned();

    let (_, after) = message
        .split_once("expected")
        .unwrap_or_else(|| panic!("{message} names what it expected"));

    after
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// The schema must have every setting that dtkn reads, and no others.
#[test]
fn names_every_setting_the_configuration_reads() {
    let schema = schema();
    let output = "source = \"t\"\n[[outputs]]\npath = \"a\"\nformat = \"css\"\n";
    let rule = "source = \"t\"\n[lint.rules]\n";

    assert_eq!(
        expected("source = \"t\"\nbogus = 1\n"),
        properties(&schema, "/properties")
    );

    assert_eq!(
        expected(&format!("{output}bogus = 1\n")),
        properties(&schema, "/definitions/output/properties")
    );

    assert_eq!(
        expected(&format!("{output}inputs = {{ theme = {{ bogus = 1 }} }}\n")),
        properties(&schema, "/definitions/context/else/properties")
    );

    assert_eq!(
        expected("source = \"t\"\n[lint]\nbogus = 1\n"),
        properties(&schema, "/definitions/lint/properties")
    );

    assert_eq!(
        expected(&format!(
            "{rule}low-contrast = {{ level = \"deny\", bogus = 1 }}\n"
        )),
        properties(&schema, "/definitions/contrast/else/properties")
    );

    assert_eq!(
        properties(&schema, "/definitions/setting/else/properties"),
        ["level", "include", "exclude"].map(str::to_owned).into()
    );

    assert_eq!(
        expected(&format!(
            "{rule}low-contrast = {{ level = \"deny\", pairs = [{{ foreground = \"a\", \
             background = \"b\", bogus = 1 }}] }}\n"
        )),
        properties(&schema, "/definitions/pair/properties")
    );

    assert_eq!(
        expected("source = \"t\"\n[[outputs]]\npath = \"a\"\nformat = \"bogus\"\n"),
        variants(&schema, "/definitions/output/properties/format/enum")
    );

    assert_eq!(
        expected(&format!("{rule}empty-group = \"bogus\"\n")),
        variants(&schema, "/definitions/level/enum")
    );

    assert_eq!(
        expected(&format!(
            "{rule}low-contrast = {{ level = \"deny\", wcag = \"bogus\" }}\n"
        )),
        variants(&schema, "/definitions/contrast/else/properties/wcag/enum")
    );

    assert_eq!(
        properties(&schema, "/definitions/lint/properties/rules/properties"),
        dtkn::Rule::ALL.iter().map(ToString::to_string).collect()
    );
}

/// Every example's `dtkn.toml` must match the schema. So must each one that
/// `dtkn init` writes.
#[test]
fn matches_the_schema_in_every_example() {
    let schema = schema();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut configs: Vec<(String, String)> = Vec::new();

    // The published package does not include the examples.
    if let Ok(dirs) = std::fs::read_dir(&examples) {
        for dir in dirs.flatten() {
            let path = dir.path().join("dtkn.toml");

            if let Ok(text) = std::fs::read_to_string(&path) {
                configs.push((path.display().to_string(), text));
            }
        }
    }

    let formats = Format::value_variants().to_vec();

    let template = |themes, resolver| init::Project {
        themes,
        resolver,
        formats: formats.clone(),
        ..init::Project::default()
    };

    let mut projects = vec![
        (PathBuf::from("."), template(false, false)),
        (PathBuf::from("."), template(true, false)),
        (PathBuf::from("."), template(false, true)),
    ];

    // A project with its own tokens, using the Tailwind example's.
    if examples.join("tailwind/tokens.json").exists() {
        for resolver in [false, true] {
            let project = init::Project {
                source: Some(examples.join("tailwind/tokens.json")),
                ..template(false, resolver)
            };

            projects.push((examples.join("tailwind"), project));
        }
    }

    for (dir, project) in projects {
        let (_, text) = project
            .plan(&dir)
            .expect("init plans its files")
            .files
            .swap_remove(0);

        configs.push((format!("init, {project:?}"), text));
    }

    for (name, text) in configs {
        let value: Value = toml::from_str(&text).expect("the configuration is TOML");
        let mut errors = Vec::new();

        check(&schema, &schema, &value, "", &mut errors);
        assert_eq!(errors, Vec::<String>::new(), "{name}");
        assert!(toml::from_str::<Config>(&text).is_ok(), "{name}");
    }
}

/// The schema must refuse each of these mistakes. Otherwise, the test above
/// would prove nothing.
#[test]
fn refuses_what_the_configuration_refuses() {
    let schema = schema();

    let mistakes = [
        "colour = true",
        "[[outputs]]\npath = \"a\"\nformat = \"scss\"",
        "[[outputs]]\nformat = \"css\"",
        "[[outputs]]\npath = \"a\"\nformat = \"css\"\ninputs = { theme = 1 }",
        "[[outputs]]\npath = \"a\"\nformat = \"css\"\ninputs = { theme = { light = \"a\" } }",
        "[lint.rules]\nempty-group = \"error\"",
        "[lint.rules]\nempty-group = 3",
        "[lint.rules]\ntier-order = { level = \"deny\", pairs = [] }",
        "[lint.rules]\nduplicate_key = \"deny\"",
        "[lint.rules]\nlow-contrast = { pairs = [] }",
        "[lint.rules]\nlow-contrast = { level = \"deny\", pairs = [{ foreground = \"a\" }] }",
        "[lint.rules]\nlow-contrast = { level = \"deny\", wcag = \"A\" }",
    ];

    for mistake in mistakes {
        let text = format!("source = \"t\"\n{mistake}\n");
        let value: Value = toml::from_str(&text).expect("the configuration is TOML");
        let mut errors = Vec::new();

        check(&schema, &schema, &value, "", &mut errors);
        assert!(!errors.is_empty(), "the schema allows {mistake}");

        assert!(
            toml::from_str::<Config>(&text).is_err(),
            "dtkn allows {mistake}"
        );
    }
}

/// Check `value` against `schema`, and return the errors. This supports
/// only what the `dtkn.toml` schema uses: `$ref`, `if`, `then`, `else`,
/// `type`, `enum`, `properties`, `required`, `additionalProperties`, and
/// `items`.
fn check(root: &Value, schema: &Value, value: &Value, at: &str, errors: &mut Vec<String>) {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let pointer = reference.trim_start_matches('#');
        let target = root.pointer(pointer).expect("the reference resolves");
        check(root, target, value, at, errors);
    }

    if let Some(condition) = schema.get("if") {
        let mut found = Vec::new();
        check(root, condition, value, at, &mut found);
        let branch = if found.is_empty() { "then" } else { "else" };

        if let Some(branch) = schema.get(branch) {
            check(root, branch, value, at, errors);
        }
    }

    let kinds: Vec<&str> = match schema.get("type") {
        Some(Value::String(kind)) => vec![kind.as_str()],
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };

    let fits = |kind: &&str| match *kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        _ => true,
    };

    if !kinds.is_empty() && !kinds.iter().any(fits) {
        errors.push(format!("{at}: is not of the type {}", kinds.join(" or ")));
        return;
    }

    if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
        && !allowed.contains(value)
    {
        errors.push(format!("{at}: {value} is not one of {allowed:?}"));
    }

    if let Some(object) = value.as_object() {
        let properties = schema.get("properties").and_then(Value::as_object);

        for name in schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !object.contains_key(name.as_str().unwrap_or_default()) {
                errors.push(format!("{at}: lacks {name}"));
            }
        }

        for (name, member) in object {
            let at = format!("{at}/{name}");

            match (
                properties.and_then(|known| known.get(name)),
                schema.get("additionalProperties"),
            ) {
                (Some(inner), _) => check(root, inner, member, &at, errors),
                (None, Some(Value::Bool(false))) => {
                    errors.push(format!("{at}: is not allowed"));
                }
                (None, Some(inner)) if inner.is_object() => {
                    check(root, inner, member, &at, errors);
                }
                _ => {}
            }
        }
    }

    if let (Some(items), Some(array)) = (schema.get("items"), value.as_array()) {
        for (index, item) in array.iter().enumerate() {
            check(root, items, item, &format!("{at}/{index}"), errors);
        }
    }
}
