//! The lint rules, which find likely mistakes in a valid document.
//!
//! What they find is reported as warnings, and the document can still be read.
//! The code of each warning is the name of its [`Rule`], which describes each
//! one.
//!
//! `raw-value` and `unused-token` are off by default, because many design
//! systems break them on purpose. A tier, `include`, or `exclude` pattern that
//! matches nothing is also reported, because it is probably misspelled.

mod contrast;
mod document;
mod lints;
mod repeated;
mod rule;
mod run;
mod tiers;

pub use contrast::{Contrast, Pair, Wcag};
pub use lints::Lints;
pub use repeated::{repeated_in_resolver, repeated_keys};
pub use rule::{Rule, UnknownRule, listed};
use run::references;
pub use run::{Scope, lint, paths, unmatched};
pub use tiers::{candidates, referenced, unused};
