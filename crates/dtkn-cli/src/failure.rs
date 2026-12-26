//! Why a command failed, and its exit code.

use std::fmt;
use std::path::PathBuf;

/// Why a command failed.
#[derive(Debug)]
pub enum Failure {
    /// A file could not be read or written.
    File {
        /// The file.
        path: PathBuf,

        /// Why it could not be read or written.
        error: std::io::Error,
    },

    /// A document is not valid. The problems name their files.
    Invalid(dtkn::Error),

    /// The command line or configuration asks for something that is not
    /// possible.
    Usage(String),

    /// The tokens are valid, but cannot be written in this format.
    Unwritable(dtkn_export::Error),

    /// An output in `dtkn.toml` could not be written, for the reason given.
    Output {
        /// The path of the output.
        path: PathBuf,

        /// Why it could not be written.
        failure: Box<Self>,
    },

    /// The tokens for an output in `dtkn.toml` could not be read, with the
    /// contexts that it chooses.
    Contexts {
        /// The path of the output.
        path: PathBuf,

        /// The contexts, such as `theme=dark`.
        inputs: String,

        /// Why they could not be read.
        failure: Box<Self>,
    },

    /// Some files have problems, which are already reported.
    Checked {
        /// How many files have problems.
        failed: usize,

        /// How many files were checked.
        of: usize,
    },

    /// Outputs that are missing or out of date.
    Stale(Vec<PathBuf>),
}

impl Failure {
    /// The exit code: 2 if the command line or configuration is wrong, and 1
    /// for anything else.
    pub const fn code(&self) -> u8 {
        match self {
            Self::Usage(_) => 2,
            Self::Output { failure, .. } | Self::Contexts { failure, .. } => failure.code(),
            _ => 1,
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Invalid(error) => error.fmt(f),
            Self::Usage(message) => f.write_str(message),
            Self::Unwritable(error) => error.fmt(f),
            Self::Output { path, failure } => {
                // Each line is about a different token, so each names the
                // output.
                for (index, line) in failure.to_string().lines().enumerate() {
                    if index > 0 {
                        f.write_str("\n")?;
                    }

                    write!(f, "{}: {line}", path.display())?;
                }

                Ok(())
            }
            Self::Contexts { path, inputs, failure } => {
                write!(f, "{} with {inputs}:\n{failure}", path.display())
            }
            Self::Checked { failed, of } => write!(f, "{failed} of {of} documents have problems"),
            Self::Stale(paths) => {
                f.write_str("out of date; run dtkn build:")?;

                for path in paths {
                    write!(f, "\n  {}", path.display())?;
                }

                Ok(())
            }
        }
    }
}
