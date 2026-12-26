//! Read `dtkn.toml`, which names the tokens to read and the files to write.
//!
//! ```toml
//! source = "tokens.resolver.json"
//! upgrade = false   # true accepts values from earlier drafts
//!
//! [[outputs]]
//! path = "build/tokens.css"
//! format = "css"
//!
//! [[outputs]]
//! path = "build/dark.css"
//! format = "css"
//! selector = "[data-theme=dark]"
//! inputs = { theme = "dark" }
//! include = ["color", "shadow"]   # only these groups
//!
//! [[outputs]]
//! path = "build/system-dark.css"
//! format = "css"
//! media = "(prefers-color-scheme: dark)"
//! inputs = { theme = "dark" }
//!
//! [[outputs]]
//! path = "build/colors.css"
//! format = "css"
//! inputs = { theme = { light = "light", dark = "dark" } }   # light-dark()
//! include = ["color"]
//!
//! [[outputs]]
//! path = "build/theme.css"
//! format = "tailwind"
//!
//! [outputs.namespaces]         # which group goes in each namespace
//! color = "color"
//! spacing = "space"
//! text = "type"
//!
//! [lint.rules]                 # run with `dtkn build` and `dtkn check`
//! duplicate-key = "deny"
//! ```
//!
//! Paths are relative to the directory that `dtkn.toml` is in.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use dtkn_export::tailwind::{self, Namespace};
use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::failure::Failure;
use crate::lint::Lint;
use crate::output::{Format, Options};
use crate::source::{self, Input};

/// The settings in a `dtkn.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The token file or resolver document to read.
    pub source: PathBuf,

    /// Whether to accept values from drafts before 2025.10, such as `"16px"`.
    #[serde(default)]
    pub upgrade: bool,

    /// The files to write.
    #[serde(default)]
    pub outputs: Vec<Output>,

    /// The level of each lint rule. If there is a `[lint]` table, `build` and
    /// `check` run the lint rules.
    pub lint: Option<Lint>,
}

impl Config {
    /// Read the configuration at `path`. Its paths are changed to start from
    /// the current directory, not from the file.
    pub fn read(path: &Path) -> Result<Self, Failure> {
        let text = source::read(path)?;

        let mut config: Self = toml::from_str(&text)
            .map_err(|error| Failure::Usage(format!("{}: {error}", path.display())))?;

        let dir = path.parent().unwrap_or_else(|| Path::new(""));
        config.source = dir.join(&config.source);

        let mut paths = BTreeSet::new();

        for output in &mut config.outputs {
            output.path = dir.join(&output.path);

            let invalid = |message: String| {
                Failure::Usage(format!(
                    "{}: {}: {message}",
                    path.display(),
                    output.path.display()
                ))
            };

            if let Some(namespace) = output
                .namespaces
                .keys()
                .find(|name| !tailwind::is_namespace(name))
            {
                return Err(invalid(format!(
                    "{namespace} is not a namespace, which has lowercase letters, digits, and hyphens"
                )));
            }

            output
                .options()
                .check(output.format, output.dark_inputs().is_some())
                .map_err(&invalid)?;

            // The second would replace the first.
            if !paths.insert(plain(&output.path)) {
                return Err(invalid("two outputs have this path".to_owned()));
            }
        }

        Ok(config)
    }
}

/// A path without `.` and `..` where possible, so that two ways to write the
/// same path are equal.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();

    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if plain.file_name().is_some() => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }

    plain
}

/// A file to write.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// The path of the file.
    pub path: PathBuf,

    /// The format to write.
    pub format: Format,

    /// The context to use for each modifier of a resolver document. Modifiers
    /// that are left out use their defaults.
    #[serde(default)]
    pub inputs: BTreeMap<String, Context>,

    /// For CSS, the selector to use; `:root` by default.
    pub selector: Option<String>,

    /// For CSS, a media query to put the rule in, such as
    /// `(prefers-color-scheme: dark)`.
    pub media: Option<String>,

    /// For CSS, a prefix for every property name.
    pub prefix: Option<String>,

    /// For Tailwind, the group to put in each namespace, such as `spacing =
    /// "space"`.
    #[serde(default)]
    pub namespaces: BTreeMap<String, String>,

    /// Write only the tokens that match these patterns, such as `["color",
    /// "palette.*.500"]`.
    #[serde(default)]
    pub include: Vec<String>,

    /// Leave out the tokens that match these patterns.
    #[serde(default)]
    pub exclude: Vec<String>,
}

impl Output {
    /// The options for the output's format.
    pub fn options(&self) -> Options {
        Options {
            selector: self.selector.clone(),
            media: self.media.clone(),
            prefix: self.prefix.clone(),
            namespaces: self
                .namespaces
                .iter()
                .map(|(name, group)| Namespace::new(name, group))
                .collect(),
            include: self.include.clone(),
            exclude: self.exclude.clone(),
        }
    }

    /// The inputs, in the form that the resolver takes. If a modifier has a
    /// light and a dark context, this has the light one.
    pub fn inputs(&self) -> Vec<Input> {
        self.choose(Context::light)
    }

    /// The inputs for the dark theme. `None` if no modifier has a light and a
    /// dark context.
    pub fn dark_inputs(&self) -> Option<Vec<Input>> {
        self.inputs
            .values()
            .any(|context| matches!(context, Context::LightDark { .. }))
            .then(|| self.choose(Context::dark))
    }

    /// Every modifier with the context that `context` picks for it.
    fn choose(&self, context: impl Fn(&Context) -> &str) -> Vec<Input> {
        self.inputs
            .iter()
            .map(|(name, chosen)| (name.clone(), context(chosen).to_owned()))
            .collect()
    }
}

/// The context to use for a modifier.
#[derive(Debug)]
pub enum Context {
    /// One context, such as `"dark"`.
    One(String),

    /// A context for light and one for dark, such as `{ light = "day", dark =
    /// "night" }`. Colors that differ become `light-dark()`.
    LightDark {
        /// The context for light.
        light: String,

        /// The context for dark.
        dark: String,
    },
}

impl Context {
    /// The context to use for light.
    fn light(&self) -> &str {
        match self {
            Self::One(context) | Self::LightDark { light: context, .. } => context,
        }
    }

    /// The context to use for dark.
    fn dark(&self) -> &str {
        match self {
            Self::One(context) | Self::LightDark { dark: context, .. } => context,
        }
    }
}

impl<'de> Deserialize<'de> for Context {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// The table form of a context.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct LightDark {
            /// The context for light.
            light: String,

            /// The context for dark.
            dark: String,
        }

        /// Reads either form, so that a mistake in one gives a useful message.
        struct Either;

        impl<'de> Visitor<'de> for Either {
            type Value = Context;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the name of a context, or a table with light and dark")
            }

            fn visit_str<E>(self, context: &str) -> Result<Context, E> {
                Ok(Context::One(context.to_owned()))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Context, A::Error> {
                LightDark::deserialize(MapAccessDeserializer::new(map))
                    .map(|LightDark { light, dark }| Context::LightDark { light, dark })
            }
        }

        deserializer.deserialize_any(Either)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use clap::ValueEnum;
    use serde_json::Value;

    use super::Config;
    use crate::init;
    use crate::output::Format;

    /// The JSON Schema for `dtkn.toml`, which editors use.
    fn schema() -> Value {
        serde_json::from_str(include_str!("../dtkn.schema.json")).expect("the schema is JSON")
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
}
