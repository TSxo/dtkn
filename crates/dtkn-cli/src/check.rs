//! `dtkn check`: read each file with every combination of its contexts. Each
//! problem is reported once, with the contexts it depends on.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use dtkn::Rule;

use crate::config::Config;
use crate::failure::Failure;
use crate::lint::{Level, Levels};
use crate::report::{self, Diagnostic, Severity, Style};
use crate::source::{Input, Source, describe, narrow};
use crate::write::{print, print_error};

/// What the command line asks `check` to do.
pub struct Asked {
    /// The files to check. If empty, the source in the configuration is
    /// checked.
    pub files: Vec<PathBuf>,

    /// The value of `--config`, if given.
    pub config: Option<PathBuf>,

    /// Whether to accept values from earlier drafts.
    pub upgrade: bool,

    /// Whether to run the lint rules. `--lint`, `--deny-warnings`, `--allow`,
    /// `--warn`, and `--deny` all turn this on.
    pub lint: bool,

    /// The rules in `--allow`, `--warn`, and `--deny`, in the order given.
    pub flags: Vec<(Rule, Level)>,
}

impl Asked {
    /// Combine the command line with the configuration, if one is used. Returns
    /// the files to check, the options to read them with, and the level of each
    /// rule. The command line overrides the configuration.
    pub fn read(self) -> Result<(Vec<PathBuf>, dtkn::Options, Levels), Failure> {
        let (files, upgrade, lint) = if self.files.is_empty() {
            let path = self.config.unwrap_or_else(|| PathBuf::from("dtkn.toml"));
            let config = Config::read(&path)?;

            (
                vec![config.source],
                self.upgrade || config.upgrade,
                config.lint,
            )
        } else {
            let config = self.config.as_deref().map(Config::read).transpose()?;
            let upgrade = config.as_ref().is_some_and(|config| config.upgrade);

            (
                self.files,
                self.upgrade || upgrade,
                config.and_then(|config| config.lint),
            )
        };

        let mut levels = lint.as_ref().map(Levels::of).unwrap_or_default();

        for (rule, level) in self.flags {
            levels.set(rule, level);
        }

        let mut options = dtkn::Options::default().upgrade(upgrade);

        if self.lint || lint.is_some() {
            options = options.lints(levels.lints(lint.as_ref()));
        }

        Ok((files, options, levels))
    }
}

/// Check each file and report everything found, before failing. Warnings from
/// denied rules are errors.
pub fn check(
    files: &[PathBuf],
    options: &dtkn::Options,
    levels: &Levels,
    deny_warnings: bool,
    style: Style,
) -> Result<(), Failure> {
    let mut failed = 0;
    let mut found = Vec::new();
    // Report this once, with the first file.
    let mut unrunnable = options
        .lints
        .as_ref()
        .map_or_else(Vec::new, |lints| levels.unrunnable(lints));

    for file in files {
        let mut diagnostics = std::mem::take(&mut unrunnable);
        diagnostics.extend(diagnostics_of(file, options));
        levels.apply(&mut diagnostics);

        let fails = diagnostics
            .iter()
            .any(|diagnostic| match diagnostic.severity {
                Severity::Error => true,
                Severity::Warning => deny_warnings,
                Severity::Note => false,
            });

        if fails {
            failed += 1;
        }

        if style == Style::Text {
            print_error(&report::text(&diagnostics));

            if !fails {
                print(&format!("ok: {}\n", file.display()))?;
            }
        }

        found.extend(diagnostics);
    }

    match style {
        Style::Text => {}
        Style::Json => print(&report::json(&found))?,
        Style::Github => print(&report::github(&found))?,
    }

    if failed == 0 {
        Ok(())
    } else {
        Err(Failure::Checked { failed, of: files.len() })
    }
}

/// Everything found in one file, with every combination of its contexts.
/// Warnings from comparing contexts come first. A warning or note found with
/// several combinations is listed once, without contexts. Errors come last.
/// They name the contexts they depend on, if any.
pub fn diagnostics_of(file: &Path, options: &dtkn::Options) -> Vec<Diagnostic> {
    let name = file.display().to_string();

    let source = match Source::read(file, options) {
        Ok(source) => source,
        Err(failure) => return Diagnostic::failed(&failure, &name),
    };

    let combinations = source.combinations();
    let mut errors: Vec<(Diagnostic, &Vec<Input>)> = Vec::new();
    let mut contrasts: Vec<(Diagnostic, &Vec<Input>)> = Vec::new();

    let mut notes: Vec<Diagnostic> = source
        .across_contexts()
        .iter()
        .map(|note| Diagnostic::of(Severity::Warning, note))
        .collect();

    let mut seen: HashSet<Diagnostic> = notes.iter().cloned().collect();

    for inputs in &combinations {
        match source.tokens(inputs) {
            Ok(parsed) => {
                let upgrades = parsed.upgrades.iter().map(|note| (Severity::Note, note));
                let warnings = parsed.warnings.iter().map(|note| (Severity::Warning, note));

                for (severity, note) in upgrades.chain(warnings) {
                    let note = Diagnostic::of(severity, note);

                    if note.rule == Some(Rule::LowContrast) {
                        contrasts.push((note, inputs));
                    } else if seen.insert(note.clone()) {
                        notes.push(note);
                    }
                }
            }
            Err(failure) => errors.extend(
                Diagnostic::failed(&failure, &name)
                    .into_iter()
                    .map(|error| (error, inputs)),
            ),
        }
    }

    notes.extend(contextual(&contrasts, &combinations));
    notes.extend(contextual(&errors, &combinations));

    notes
}

/// Findings that can depend on the chosen contexts, such as low contrast. Each
/// is listed once for each choice of contexts it is found with. Only the
/// modifiers that make a difference are named.
fn contextual(found: &[(Diagnostic, &Vec<Input>)], all: &[Vec<Input>]) -> Vec<Diagnostic> {
    // Each distinct finding, in the order found.
    let mut order: Vec<&Diagnostic> = Vec::new();
    let mut found_with: HashMap<&Diagnostic, Vec<&Vec<Input>>> = HashMap::new();

    for (diagnostic, inputs) in found {
        let combinations = found_with.entry(diagnostic).or_default();

        if combinations.is_empty() {
            order.push(diagnostic);
        }

        combinations.push(inputs);
    }

    let mut diagnostics: Vec<Diagnostic> = order
        .into_iter()
        .flat_map(|diagnostic| {
            let inputs = &found_with[diagnostic];

            narrow(inputs, all).into_iter().map(|inputs| {
                let described = Some(describe(&inputs)).filter(|described| !described.is_empty());

                diagnostic.clone().with(described)
            })
        })
        .collect();

    diagnostics.sort_by(|a, b| a.inputs.cmp(&b.inputs));

    diagnostics
}
