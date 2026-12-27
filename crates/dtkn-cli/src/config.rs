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

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use dtkn_export::tailwind::{self, Namespace};
use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::failure::Failure;
use crate::lint::Lint;
use crate::output::{Format, Options};
use crate::paths::Target;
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

        let mut targets: Vec<Target> = Vec::new();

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
            let target = Target::of(&output.path)
                .map_err(|error| Failure::File { path: output.path.clone(), error })?;

            if targets.iter().any(|other| other.is(&target)) {
                return Err(invalid("two outputs write to this file".to_owned()));
            }

            targets.push(target);
        }

        Ok(config)
    }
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
mod tests;
