//! `dtkn init`: create the files of a new project.
//!
//! Always writes a `dtkn.toml`. The other files depend on the flags:
//!
//! - With no flags, a token file.
//! - With `--themes`, a palette, a light and a dark theme, and a resolver
//!   document that combines them.
//! - With `--resolver`, a token file and a resolver document, to add modifiers
//!   to later.
//! - With `--source`, none, because the project already has tokens.
//!
//! Existing files are never replaced. The projects in `examples/basic` and
//! `examples/themes` are what this writes with no flags and with `--themes`. A
//! test checks that they stay the same.

mod paths;
mod plan;
mod write;

pub use plan::Project;
pub use write::init;
