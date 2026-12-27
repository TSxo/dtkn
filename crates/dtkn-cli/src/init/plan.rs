//! Decide which files `dtkn init` writes, and what is in them.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use dtkn_export::tailwind::Namespace;

use crate::failure::Failure;
use crate::output::{self, Format, Options};
use crate::paths::relative;
use crate::source::{self, Input, Source};

/// The token file of a project without themes.
const BASIC: &[(&str, &str)] = &[(
    "tokens.json",
    include_str!("../../templates/basic/tokens.json"),
)];

/// The token files of a project with a light and a dark theme.
const THEMES: &[(&str, &str)] = &[
    (
        "tokens.resolver.json",
        include_str!("../../templates/themes/tokens.resolver.json"),
    ),
    (
        "tokens/palette.json",
        include_str!("../../templates/themes/tokens/palette.json"),
    ),
    (
        "tokens/light.json",
        include_str!("../../templates/themes/tokens/light.json"),
    ),
    (
        "tokens/dark.json",
        include_str!("../../templates/themes/tokens/dark.json"),
    ),
];

/// The name of the resolver document.
const RESOLVER: &str = "tokens.resolver.json";

/// Tailwind's namespaces, and common names for the group that goes in each. The
/// first name that fits is used.
const NAMESPACES: &[(&str, &[&str])] = &[
    ("color", &["color", "colors"]),
    ("spacing", &["space", "spacing"]),
    ("radius", &["radius", "radii"]),
    (
        "font",
        &["font.family", "fontFamily", "font-family", "font", "fonts"],
    ),
    ("font-weight", &["font.weight", "fontWeight", "font-weight"]),
    ("text", &["type", "typography", "text"]),
    ("shadow", &["shadow", "shadows"]),
];

/// What the command line asks `dtkn init` to write.
#[derive(Debug, Default)]
pub struct Project {
    /// Whether to create a light and a dark theme.
    pub themes: bool,

    /// Whether to add a resolver document with one set.
    pub resolver: bool,

    /// A token file or resolver document that the project already has. The path
    /// starts from the current directory. In `dtkn.toml`, it is written so that
    /// it starts from the project's directory, as `cargo add --path` does.
    pub source: Option<PathBuf>,

    /// The formats to write, in order. Repeats are ignored.
    pub formats: Vec<Format>,
}

impl Project {
    /// Decide which files to write in `dir`. Fails if the `--source` file
    /// cannot be read, or if it is already a resolver document and `--resolver`
    /// is given.
    pub fn plan(&self, dir: &Path) -> Result<Plan, Failure> {
        let mut files = Vec::new();

        let source = match &self.source {
            None if self.themes => {
                files.extend(template(THEMES));

                RESOLVER.to_owned()
            }
            None if self.resolver => {
                files.extend(template(BASIC));
                files.push((PathBuf::from(RESOLVER), resolver("tokens.json")));

                RESOLVER.to_owned()
            }
            None => {
                files.extend(template(BASIC));

                "tokens.json".to_owned()
            }
            Some(path) => {
                if !path.is_file() {
                    return Err(Failure::Usage(format!("{} is not a file", path.display())));
                }

                let text = source::read(path)?;

                let name = relative(dir, path)
                    .map_err(|error| Failure::File { path: path.clone(), error })?;

                if self.resolver && source::is_resolver(&text) {
                    return Err(Failure::Usage(format!(
                        "{name} is a resolver document already; leave out --resolver"
                    )));
                }

                if self.resolver {
                    files.push((PathBuf::from(RESOLVER), resolver(&name)));

                    RESOLVER.to_owned()
                } else {
                    name
                }
            }
        };

        let own = self.source.as_deref().map(inspect);
        let config = self.config(&source, own.as_ref());
        files.insert(0, (PathBuf::from("dtkn.toml"), config));

        Ok(Plan { files, problem: own.and_then(|own| own.problem) })
    }

    /// The text of `dtkn.toml`. `source` is the path of the tokens. Each format
    /// is written once, in the order given.
    fn config(&self, source: &str, own: Option<&Own>) -> String {
        let mut text = String::from(
            "# Settings for dtkn. Run `dtkn build` to write the files below, or `dtkn check`\n\
             # to look for problems. Paths are relative to this file.\n\
             #\n\
             # Every setting: https://tsxo.github.io/dtkn/configuration.html\n\n\
             # The tokens to read.\n",
        );

        let _ = writeln!(text, "source = {}", quoted(source));

        if own.is_some_and(|own| own.upgrade) {
            text.push_str(
                "\n# Accept older values, such as \"#0066ff\" and \"16px\". To convert a token file,\n\
                 # run `dtkn migrate FILE --write`. Then you can remove this setting.\n\
                 upgrade = true\n",
            );
        }

        if own.is_some_and(|own| !own.inputs.is_empty()) {
            text.push_str(
                "\n# Some of your modifiers have no default, so each output below has to choose a\n\
                 # context for them in `inputs`. These are the first ones. Change them if you want\n\
                 # others, and add an output for each combination you need.\n",
            );
        }

        let mut seen = Vec::new();

        for format in &self.formats {
            if !seen.contains(format) {
                seen.push(*format);
                text.push_str(&self.outputs(*format, own));
            }
        }

        text.push_str(match own {
            Some(_) => OWN_LINT,
            None if self.themes => THEMES_LINT,
            None => BASIC_LINT,
        });

        text
    }

    /// The outputs for one format.
    fn outputs(&self, format: Format, own: Option<&Own>) -> String {
        let inputs = own.map_or_else(String::new, |own| inputs_line(&own.inputs));

        let output = |path: &str, format: &str| {
            format!("\n[[outputs]]\npath = \"{path}\"\nformat = \"{format}\"\n{inputs}")
        };

        match format {
            Format::Css if self.themes => [
                "\n# Every token, in the light theme.",
                &output("build/tokens.css", "css"),
                "\n# The dark theme's colors, for a page that sets data-theme=\"dark\".",
                &output("build/dark.css", "css"),
                "selector = \"[data-theme=dark]\"\ninputs = { theme = \"dark\" }\ninclude = [\"color\"]\n",
                "\n# The same colors, for a page that sets no theme when the system is set to dark.",
                &output("build/dark-system.css", "css"),
                "selector = \":root:not([data-theme])\"\nmedia = \"(prefers-color-scheme: dark)\"\n\
                 inputs = { theme = \"dark\" }\ninclude = [\"color\"]\n",
            ]
            .concat(),
            Format::Css => output("build/tokens.css", "css"),
            Format::Tailwind => match own {
                Some(own) if own.namespaces.is_empty() => TAILWIND_UNMAPPED.to_owned(),
                Some(own) => {
                    let lines: Vec<String> = own
                        .namespaces
                        .iter()
                        .map(|Namespace { name, group, .. }| format!("{name} = {}", quoted(group)))
                        .collect();

                    "\n# A Tailwind theme. Each line puts a group of tokens in one of its namespaces.".to_owned()
                        + &output("build/theme.css", "tailwind")
                        + &namespaces_table(&lines)
                }
                None if self.themes => {
                    output("build/theme.css", "tailwind") + "namespaces = { color = \"color\" }\n"
                }
                None => {
                    output("build/theme.css", "tailwind")
                        + "\n[outputs.namespaces]\ncolor = \"color\"\nspacing = \"space\"\n\
                           radius = \"radius\"\nfont = \"font.family\"\n\
                           font-weight = \"font.weight\"\n"
                }
            },
            Format::Js => output("build/tokens.js", "js"),
            Format::Ts => output("build/tokens.ts", "ts"),
            Format::Json => output("build/tokens.json", "json"),
            Format::Dtcg => output("build/tokens.resolved.json", "dtcg"),
        }
    }
}

/// The files that `dtkn init` writes.
#[derive(Debug)]
pub struct Plan {
    /// The path of each file in the project, and its text.
    pub files: Vec<(PathBuf, String)>,

    /// Why the `--source` document cannot be read, if there is a problem.
    pub problem: Option<String>,
}

/// What is known about a document that the project already has.
#[derive(Debug, Default)]
struct Own {
    /// Whether it has values from an earlier draft.
    upgrade: bool,

    /// For Tailwind, the document's groups that fit a namespace. Empty if there
    /// are none, or if the document cannot be read.
    namespaces: Vec<Namespace>,

    /// The contexts that every output must choose, because their modifiers have
    /// no default.
    inputs: Vec<Input>,

    /// Why the document cannot be read, if there is a problem.
    problem: Option<String>,
}

/// The `namespaces` of an output, from lines such as `spacing = "space"`. One
/// line is written inline. More get a table of their own, like other settings
/// with several keys.
fn namespaces_table(lines: &[String]) -> String {
    match lines {
        [line] => format!("namespaces = {{ {line} }}\n"),
        _ => format!("\n[outputs.namespaces]\n{}\n", lines.join("\n")),
    }
}

/// The `inputs` of an output, such as `inputs = { theme = "light" }`. Empty if
/// there are none.
fn inputs_line(inputs: &[Input]) -> String {
    if inputs.is_empty() {
        return String::new();
    }

    let table: toml::Table = inputs
        .iter()
        .map(|(name, context)| (name.clone(), context.clone().into()))
        .collect();

    format!("inputs = {}\n", toml::Value::Table(table))
}

/// The files of a template, by their paths in the project.
fn template(files: &[(&str, &str)]) -> impl Iterator<Item = (PathBuf, String)> {
    files
        .iter()
        .map(|(path, text)| (PathBuf::from(path), (*text).to_owned()))
}

/// A resolver document with one set, which uses the token file at `path`.
fn resolver(path: &str) -> String {
    let path = serde_json::to_string(path).unwrap_or_default();

    format!(
        "{{\n  \"version\": \"2025.10\",\n  \"sets\": {{\n    \"tokens\": {{ \"sources\": [{{ \"$ref\": {path} }}] }}\n  }},\n  \
         \"resolutionOrder\": [{{ \"$ref\": \"#/sets/tokens\" }}]\n}}\n"
    )
}

/// Write `text` as a TOML string.
fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

/// Read the document at `path` to find out whether it needs `upgrade`, and
/// which of its groups Tailwind can use.
fn inspect(path: &Path) -> Own {
    let options = dtkn::Options::default().upgrade(true);

    let read = Source::read(path, &options).and_then(|source| {
        let inputs = source.needed_inputs();

        Ok((source.tokens(&inputs)?, inputs))
    });

    let (parsed, inputs) = match read {
        Ok(read) => read,
        Err(failure) => {
            let text = failure.to_string();
            let first = text.lines().next().unwrap_or_default();

            return Own {
                problem: Some(format!(
                    "{} has problems, the first: {first}",
                    path.display()
                )),
                ..Own::default()
            };
        }
    };

    let renders = |namespaces: &[Namespace]| {
        let options = Options {
            namespaces: namespaces.to_vec(),
            ..Options::default()
        };

        output::render(&parsed.tokens, None, Format::Tailwind, &options).is_ok()
    };

    let mut namespaces: Vec<Namespace> = NAMESPACES
        .iter()
        .filter_map(|(name, groups)| {
            groups
                .iter()
                .map(|group| Namespace::new(*name, *group))
                .find(|namespace| renders(std::slice::from_ref(namespace)))
        })
        .collect();

    if !renders(&namespaces) {
        namespaces.clear();
    }

    Own {
        upgrade: !parsed.upgrades.is_empty(),
        namespaces,
        inputs,
        problem: None,
    }
}

/// The Tailwind output if none of the groups has a common name.
const TAILWIND_UNMAPPED: &str = "
# A Tailwind theme. dtkn couldn't tell which of your groups go in Tailwind's
# namespaces. Put your group names on the right, then remove the #s:
#
# [[outputs]]
# path = \"build/theme.css\"
# format = \"tailwind\"
#
# [outputs.namespaces]
# color = \"color\"
# spacing = \"space\"
";

/// The lint settings of a project without themes.
const BASIC_LINT: &str = "
# Stop the build if text is too hard to read on its background. Add a pair for
# each text color you use.
[lint.rules.low-contrast]
level = \"deny\"
pairs = [
  { foreground = \"color.text\", background = \"color.background\" },
]
";

/// The lint settings of a project with themes.
const THEMES_LINT: &str = "
# The layers of the design system, starting with the most basic.
[lint]
tiers = [\"palette\", \"color\"]

# Stop the build if a palette color refers to a theme color, or if one theme is
# missing a color that the other has.
[lint.rules]
tier-order = \"deny\"
incomplete-context = \"deny\"

# Stop the build if text is too hard to read on its background, in any theme.
[lint.rules.low-contrast]
level = \"deny\"
pairs = [
  { foreground = \"color.text\", background = \"color.background\" },
  { foreground = \"color.text\", background = \"color.surface\" },
  { foreground = \"color.on-accent\", background = \"color.accent\" },
]
";

/// The lint settings of a project that already has tokens. They are commented
/// out, for the user to choose.
const OWN_LINT: &str = "
# To stop the build if text is too hard to read on its background, put the names
# of your own colors below and remove the #s. This also turns on the other lint
# rules. To see what they find first, run `dtkn check --lint`.
#
# [lint.rules.low-contrast]
# level = \"deny\"
# pairs = [
#   { foreground = \"color.text\", background = \"color.background\" },
# ]
";

#[cfg(test)]
mod tests {
    use super::{Project, quoted, resolver};
    use crate::output::Format;

    #[test]
    fn writes_each_format_once_in_the_order_given() {
        let project = Project {
            formats: vec![Format::Ts, Format::Css, Format::Ts],
            ..Project::default()
        };

        let text = project.config("tokens.json", None);
        let ts = text.find("build/tokens.ts").expect("writes TypeScript");
        let css = text.find("build/tokens.css").expect("writes CSS");

        assert!(ts < css);
        assert_eq!(text.matches("build/tokens.ts").count(), 1);
    }

    #[test]
    fn quotes_paths_in_the_resolver_and_configuration() {
        let document = resolver("my \"tokens\".json");
        let parsed: serde_json::Value = serde_json::from_str(&document).expect("valid JSON");

        assert_eq!(
            parsed["sets"]["tokens"]["sources"][0]["$ref"],
            "my \"tokens\".json"
        );

        for path in ["a\"b", "it's", "c:\\tokens.json"] {
            let line = format!("source = {}", quoted(path));
            let read: toml::Table = toml::from_str(&line).expect("valid TOML");

            assert_eq!(read["source"].as_str(), Some(path));
        }
    }
}
