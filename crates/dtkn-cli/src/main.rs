//! The `dtkn` command, which checks, converts, and exports design tokens.

mod build;
mod check;
mod config;
mod failure;
mod init;
mod lint;
mod migrate;
mod output;
mod paths;
mod report;
mod select;
mod source;
mod write;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{ArgMatches, Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use dtkn::Rule;

use crate::failure::Failure;
use crate::lint::Level;
use crate::output::{Format, Options};
use crate::report::Style;
use crate::source::{Input, Source};
use crate::write::{print, print_error, refuse_to_replace, write};

/// Turn design tokens in the DTCG 2025.10 format into code.
#[derive(Parser)]
#[command(name = "dtkn", version, about)]
struct Cli {
    /// The command to run.
    #[command(subcommand)]
    command: Command,
}

/// The commands. These comments are the text of `--help`.
#[derive(Subcommand)]
enum Command {
    /// Find problems in your tokens.
    ///
    /// Checks the source in dtkn.toml, with its lint rules. If you name files,
    /// checks those instead, and doesn't use dtkn.toml unless you pass
    /// --config. A resolver document is checked with every combination of its
    /// contexts.
    Check {
        /// The token files or resolver documents to check, instead of the
        /// source in dtkn.toml.
        files: Vec<PathBuf>,

        /// The configuration to use, instead of dtkn.toml.
        ///
        /// If you name files too, only its lint rules and its upgrade setting
        /// are used.
        #[arg(long, short)]
        config: Option<PathBuf>,

        /// Accept values from drafts before 2025.10, such as "16px", and note
        /// each one.
        #[arg(long)]
        upgrade: bool,

        /// Run the lint rules that are on by default.
        ///
        /// These are deprecated-reference, hex-mismatch, empty-group,
        /// case-collision, duplicate-key, and incomplete-context. With the
        /// settings they need in dtkn.toml, tier-order and low-contrast run
        /// too. To run raw-value or unused-token, use --warn or --deny.
        #[arg(long)]
        lint: bool,

        /// Turn a lint rule off, such as empty-group. Repeat for more rules.
        #[arg(long, value_name = "RULE")]
        allow: Vec<Rule>,

        /// Report what a lint rule finds as warnings. Repeat for more rules.
        #[arg(long, value_name = "RULE")]
        warn: Vec<Rule>,

        /// Report what a lint rule finds as errors, which fail the check.
        /// Repeat for more rules.
        ///
        /// If you set a rule more than once, the last one counts.
        #[arg(long, value_name = "RULE")]
        deny: Vec<Rule>,

        /// Run the lint rules, and fail on warnings too.
        #[arg(long)]
        deny_warnings: bool,

        /// How to print the problems.
        #[arg(long, value_enum, default_value_t)]
        format: Style,
    },

    /// Convert a token file written for a draft before 2025.10.
    ///
    /// Rewrites values such as "#0066ff" and "16px" in the 2025.10 form, and
    /// lists each change. Prints the result unless you pass --output or
    /// --write.
    Migrate {
        /// The token file to convert.
        file: PathBuf,

        /// Save the result to this file.
        #[arg(long, short, conflicts_with = "write")]
        output: Option<PathBuf>,

        /// Change the file itself.
        #[arg(long)]
        write: bool,
    },

    /// Show every token, with its type and value.
    List(Read),

    /// Print the tokens as DTCG, with every reference replaced.
    ///
    /// Use this for tools that read DTCG files but can't follow references.
    Resolve(Read),

    /// Write the tokens in one format, without a dtkn.toml.
    ///
    /// To write several files at once, list them in dtkn.toml and use dtkn
    /// build.
    Export {
        /// What to read, and how.
        #[command(flatten)]
        read: Read,

        /// The format to write.
        #[arg(long, short, value_enum)]
        format: Format,

        /// For CSS, the selector to use; :root by default.
        #[arg(long)]
        selector: Option<String>,

        /// For CSS, a media query to put the rule in, such as
        /// "(prefers-color-scheme: dark)".
        #[arg(long)]
        media: Option<String>,

        /// For CSS, a prefix for every property name.
        #[arg(long)]
        prefix: Option<String>,

        /// For Tailwind, puts a group in a namespace, such as spacing=space.
        /// Repeat for more namespaces.
        #[arg(long = "namespace", value_name = "NAMESPACE=GROUP", value_parser = output::namespace)]
        namespaces: Vec<dtkn_export::tailwind::Namespace>,

        /// Write only the tokens that match, such as color or palette.*.500.
        /// Repeat for more patterns.
        ///
        /// A pattern that names a group matches every token in it, and * stands
        /// for any one name.
        #[arg(long, value_name = "PATTERN")]
        include: Vec<String>,

        /// Leave out the tokens that match. Repeat for more patterns.
        #[arg(long, value_name = "PATTERN")]
        exclude: Vec<String>,

        /// Write to this file instead of the terminal.
        #[arg(long, short)]
        output: Option<PathBuf>,
    },

    /// Create a project, or a dtkn.toml for tokens you have.
    ///
    /// Never replaces a file. If one it needs to create exists, it writes
    /// nothing.
    Init {
        /// The directory to create the files in.
        #[arg(default_value = ".")]
        dir: PathBuf,

        /// Create a light and a dark theme.
        #[arg(long, conflicts_with = "source")]
        themes: bool,

        /// Also create tokens.resolver.json, so that you can add themes later.
        ///
        /// --themes creates its own, so the two can't be combined.
        #[arg(long, conflicts_with = "themes")]
        resolver: bool,

        /// Use this token file or resolver document, instead of creating a
        /// token file.
        #[arg(long, value_name = "PATH")]
        source: Option<PathBuf>,

        /// The formats to set up, such as css,tailwind.
        #[arg(
            long = "format",
            short,
            value_enum,
            value_delimiter = ',',
            default_value = "css"
        )]
        formats: Vec<Format>,
    },

    /// Write every output in dtkn.toml.
    ///
    /// Nothing is written if the tokens have errors, a lint rule set to deny
    /// finds something, or one of the outputs can't hold its tokens.
    Build {
        /// The configuration to use.
        #[arg(long, short, default_value = "dtkn.toml")]
        config: PathBuf,

        /// Write nothing, and fail if an output is missing or out of date.
        #[arg(long)]
        check: bool,
    },

    /// Set up tab completion in your shell.
    ///
    /// Prints a script to load from your shell's startup file: `eval "$(dtkn
    /// completions bash)"` for bash, `source <(dtkn completions zsh)` for zsh,
    /// or `dtkn completions fish | source` for fish. In zsh, `autoload -Uz
    /// compinit && compinit` has to come first.
    Completions {
        /// Your shell.
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

/// The document to read, and how to read it.
#[derive(Args)]
struct Read {
    /// The token file or resolver document to read.
    file: PathBuf,

    /// Choose a context of a resolver document, such as theme=dark. Repeat for
    /// more modifiers; others use their defaults.
    #[arg(long = "input", short, value_name = "NAME=CONTEXT", value_parser = source::input)]
    inputs: Vec<Input>,

    /// Accept values from drafts before 2025.10, such as "16px".
    #[arg(long)]
    upgrade: bool,
}

fn main() -> ExitCode {
    let matches = Cli::command().get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());

    let outcome = match cli.command {
        Command::Check {
            files,
            config,
            upgrade,
            lint,
            allow,
            warn,
            deny,
            deny_warnings,
            format,
        } => {
            let flags = matches
                .subcommand_matches("check")
                .map_or_else(Vec::new, |matches| {
                    in_order(
                        matches,
                        [
                            ("allow", Level::Allow, allow),
                            ("warn", Level::Warn, warn),
                            ("deny", Level::Deny, deny),
                        ],
                    )
                });

            let lint = lint || deny_warnings || !flags.is_empty();
            let asked = check::Asked { files, config, upgrade, lint, flags };

            asked.read().and_then(|(files, options, levels)| {
                check::check(&files, &options, &levels, deny_warnings, format)
            })
        }
        Command::Migrate { file, output, write } => {
            migrate::migrate(&file, output.as_deref(), write)
        }
        Command::List(read) => tokens(&read).and_then(|group| print(&output::list(&group))),
        Command::Resolve(read) => {
            tokens(&read).and_then(|group| print(&dtkn_export::json::document(&group)))
        }

        Command::Export {
            read,
            format,
            selector,
            media,
            prefix,
            namespaces,
            include,
            exclude,
            output: file,
        } => {
            let options = Options {
                selector,
                media,
                prefix,
                namespaces,
                include,
                exclude,
            };

            export(&read, format, &options, file.as_deref())
        }
        Command::Init { dir, themes, resolver, source, formats } => {
            init::init(&dir, &init::Project { themes, resolver, source, formats })
        }
        Command::Build { config, check } => build::build(&config, check),
        Command::Completions { shell } => completions(shell),
    };

    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            print_error(&format!("{failure}\n"));

            ExitCode::from(failure.code())
        }
    }
}

/// Print the completion script for `shell`.
fn completions(shell: clap_complete::Shell) -> Result<(), Failure> {
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "dtkn", &mut script);

    print(&String::from_utf8_lossy(&script))
}

/// Write the tokens to `file`, or to standard output if there is none. Fails if
/// `file` is one that the tokens are in.
fn export(
    read: &Read,
    format: Format,
    options: &Options,
    file: Option<&Path>,
) -> Result<(), Failure> {
    let source = source(read)?;

    if let Some(file) = file {
        let mut files = source.files();
        files.push(read.file.clone());
        refuse_to_replace(file, &files)?;
    }

    let tokens = source.tokens(&read.inputs)?.tokens;
    let text = output::render(&tokens, None, format, options)?;

    file.map_or_else(|| print(&text), |file| write(file, &text))
}

/// The level that each flag gives a rule, in the order of the command line.
/// clap keeps the values of each flag separately, with their positions.
fn in_order<const N: usize>(
    matches: &ArgMatches,
    flags: [(&str, Level, Vec<Rule>); N],
) -> Vec<(Rule, Level)> {
    let mut found: Vec<(usize, Rule, Level)> = Vec::new();

    for (id, level, rules) in flags {
        let indices = matches.indices_of(id).into_iter().flatten();

        found.extend(indices.zip(rules).map(|(index, rule)| (index, rule, level)));
    }

    found.sort_by_key(|(index, ..)| *index);
    found
        .into_iter()
        .map(|(_, rule, level)| (rule, level))
        .collect()
}

/// Read the document for a command.
fn source(read: &Read) -> Result<Source, Failure> {
    let options = dtkn::Options::default().upgrade(read.upgrade);

    Source::read(&read.file, &options)
}

/// Read the tokens for a command.
fn tokens(read: &Read) -> Result<dtkn::Group, Failure> {
    Ok(source(read)?.tokens(&read.inputs)?.tokens)
}
