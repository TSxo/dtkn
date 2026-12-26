//! Combine token files with a resolver document, as the Resolver module of the
//! DTCG 2025.10 specification describes.
//!
//! A resolver has sets of tokens, and modifiers with contexts such as `light`
//! and `dark`. Its `resolutionOrder` lists which sets and modifiers to use, in
//! order. Resolving merges the files in that order, and then follows references
//! in the merged document. This means that:
//!
//! - A later token replaces an earlier one at the same path, and keeps its
//!   place in the order.
//! - Groups are merged, and new members go at the end.
//! - Properties are merged too. If one file sets `$type` to `color` at its root
//!   and a later file sets it to `dimension`, the tokens that depend on it
//!   become dimensions. To avoid this, set `$type` on groups, not on the root
//!   of a file.
//!
//! This crate doesn't read files. For a source such as `{ "$ref":
//! "base.tokens.json" }`, it calls a function that you provide. To use part of
//! a file, add a pointer, such as `base.tokens.json#/color`.
//!
//! A `$ref` that starts with `#` points into the resolver document itself:
//!
//! - `#/sets/<name>` is a set.
//! - `#/modifiers/<name>` is a modifier.
//! - Anything else, such as `#/$defs/…`, is the tokens written there.
//!
//! Keys beside a `$ref` replace the same keys of what it points to. Their
//! contents are not merged.
//!
//! All of this is about a `$ref` in the resolver's sources and resolution
//! order. A `$ref` inside a token is an ordinary token reference, which is
//! followed after merging.

mod compose;
mod document;
mod lint;
mod merge;
mod read;
mod reference;

pub use document::{Modifier, Resolver};
use document::{Source, Step};
