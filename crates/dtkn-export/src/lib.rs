//! Write design tokens as CSS, Tailwind, JavaScript, TypeScript, and JSON.
//!
//! Read your tokens with [`dtkn`], then pass the [`dtkn::Group`] to one of
//! these modules:
//!
//! | Module       | Writes                                                               |
//! | ------------ | -------------------------------------------------------------------- |
//! | [`css`]      | CSS custom properties, with references kept as `var()`               |
//! | [`tailwind`] | a Tailwind CSS v4 theme                                              |
//! | [`js`]       | a JavaScript or TypeScript module                                    |
//! | [`json`]     | a flat JSON object, or a DTCG document with every reference replaced |
//!
//! [`css`] and [`tailwind`] can also write a light and a dark theme together,
//! with CSS's `light-dark()` function.
//!
//! Each function returns a string and doesn't write any files. CSS and Tailwind
//! output can fail, and the [`Error`] says which tokens are at fault.
//!
//! ```
//! # use dtkn_export::css;
//! let tokens = dtkn::parse(
//!     r#"{
//!         "space": {
//!             "$type": "dimension",
//!             "small": { "$value": { "value": 4, "unit": "px" } },
//!             "gap": { "$value": "{space.small}" }
//!         }
//!     }"#,
//! )?;
//!
//! assert_eq!(
//!     css::stylesheet(&tokens, &css::Options::default())?,
//!     ":root {\n  --space-small: 4px;\n  --space-gap: var(--space-small);\n}\n"
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod css;
pub mod js;
pub mod json;
pub mod tailwind;

mod error;
#[cfg(test)]
mod test_support;

pub use error::{Difference, Error, Mismatched, Misplaced};
