//! Read design tokens in the format of the W3C Design Tokens Community Group
//! (DTCG), version 2025.10.
//!
//! [`parse`](parse()) reads a token document into [`Group`]s and [`Token`]s.
//! Each token has a typed [`Value`], checked against the specification, with
//! every reference followed:
//!
//! ```
//! # fn main() -> Result<(), dtkn::Error> {
//! let document = dtkn::parse(
//!     r#"{
//!         "palette": {
//!             "$type": "color",
//!             "black": { "$value": { "colorSpace": "srgb", "components": [0, 0, 0] } }
//!         },
//!         "text": { "$value": "{palette.black}" }
//!     }"#,
//! )?;
//!
//! let text = document.token("text").expect("text is a token");
//! assert_eq!(text.kind(), dtkn::Type::Color);
//! assert_eq!(text.reference.as_deref(), Some("palette.black"));
//! # Ok(())
//! # }
//! ```
//!
//! To visit every token, use [`Group::tokens`]. To write tokens as CSS,
//! Tailwind, JavaScript, TypeScript, or JSON, use the `dtkn-export` crate.
//!
//! # Themes
//!
//! A resolver document combines token files into themes and other variations.
//! [`Resolver`] reads one, and [`Resolver::resolve`] gives you the tokens for
//! the contexts you choose. This crate doesn't read files itself, so you pass a
//! function that does:
//!
//! ```no_run
//! use std::fs;
//! use std::path::Path;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let dir = Path::new("tokens");
//! let resolver = dtkn::Resolver::parse(&fs::read_to_string(dir.join("tokens.resolver.json"))?)?;
//!
//! let dark = resolver.resolve(&[("theme", "dark")], |path| {
//!     fs::read_to_string(dir.join(path))
//! })?;
//! # Ok(())
//! # }
//! ```
//!
//! # Errors
//!
//! An [`Error`] lists the first problem of every token and group that has one,
//! not only of the first token. Reading has three stages, so fixing the
//! problems in one can reveal more in the next. Each [`Problem`] has a message,
//! the token's path, and its [`Position`]:
//!
//! ```
//! let error = dtkn::parse(r#"{ "gap": { "$value": "{space.small}" } }"#).unwrap_err();
//!
//! assert_eq!(
//!     error.to_string(),
//!     "1:12: gap: refers to space.small, which is not a token"
//! );
//! ```
//!
//! # References
//!
//! A reference such as `{palette.black}` can stand for a whole value, for one
//! part of a value, such as a border's color, or for one item in a list, such
//! as a shadow. A JSON Pointer, such as `{ "$ref": "#/palette/black/$value" }`,
//! can do the same, and can also point to a smaller part, such as one component
//! of a color.
//!
//! [`Token::value`] always has the final value. If you want your output to keep
//! the links between tokens, [`Token::reference`] and [`Token::parts`] say
//! which tokens the value came from.
//!
//! # Lints and earlier drafts
//!
//! [`parse_with`] takes [`Options`] for two extra features:
//!
//! - **Lints** look for likely mistakes in valid documents. [`Rule`] describes
//!   each one.
//! - **Upgrading** accepts values from drafts before 2025.10, such as
//!   `"#0066ff"` for a color or `"16px"` for a dimension. To convert a document
//!   instead, use [`upgrade()`].
//!
//! ```
//! # fn main() -> Result<(), dtkn::Error> {
//! let text = r##"{
//!   "brand": { "$type": "color", "$value": "#0066ff", "$deprecated": true },
//!   "link": { "$value": "{brand}" }
//! }"##;
//!
//! let options = dtkn::Options::default().upgrade(true).lint(true);
//! let parsed = dtkn::parse_with(text, &options)?;
//!
//! assert_eq!(parsed.upgrades.len(), 1);
//! assert_eq!(
//!     parsed.warnings[0].to_string(),
//!     "3:13: link: refers to brand, which is deprecated"
//! );
//! # Ok(())
//! # }
//! ```
//!
//! # Writing a document
//!
//! [`Group`] implements [`serde::Serialize`]. It is written as a DTCG document
//! in which every reference is replaced and every token has its own `$type`:
//!
//! ```
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let document = dtkn::parse(
//!     r#"{
//!         "size": { "$type": "dimension", "$value": { "value": 4, "unit": "px" } },
//!         "gap": { "$value": "{size}" }
//!     }"#,
//! )?;
//!
//! let written = serde_json::to_value(&document)?;
//!
//! assert_eq!(written["gap"]["$type"], "dimension");
//! assert_eq!(written["gap"]["$value"], serde_json::json!({ "value": 4, "unit": "px" }));
//! # Ok(())
//! # }
//! ```

// A document is read in three stages. Each one reports the first problem of
// every token and group:
// 1. `extend` copies the members of extended groups.
// 2. `walk` checks names and `$` properties, and collects the tokens.
// 3. `resolve` finds each token's type, follows its references, and reads its
//    value.
//
// For a resolver document, `resolver` first combines the files into one
// document.

pub mod value;

mod budget;
mod error;
mod extend;
mod json;
mod lint;
mod options;
mod parse;
mod path;
mod pointer;
mod position;
mod resolve;
mod resolver;
mod strict;
mod tree;
mod upgrade;
mod walk;

#[cfg(test)]
mod test_support;

pub use error::{Error, Problem};
pub use lint::{Contrast, Lints, Pair, Rule, UnknownRule, Wcag};
pub use options::Options;
pub use parse::{Parsed, parse, parse_with};
pub use path::matches;
pub use position::Position;
pub use resolver::{Modifier, Resolver};
pub use tree::{Deprecated, Extensions, Group, Member, PartReference, Token};
pub use upgrade::{Upgrade, upgrade};
pub use value::{Type, Value};
