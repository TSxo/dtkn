//! Find each token's type, follow its references, and read its value.
//!
//! If a token's whole value is a reference, it gets the type and value of the
//! token it refers to.
//!
//! In a value with several parts, a reference can stand for the parts that the
//! specification lists, such as the `color` of a border. It must refer to a
//! token of the right type. In a list of shadows or gradient stops, a reference
//! stands for one item. It can refer to a list only if the list has exactly one
//! item. Longer lists are an error, because dtkn doesn't merge lists.
//!
//! A JSON Pointer, `{ "$ref": "#/…" }`, can stand for any value or part of a
//! value:
//!
//! - `#/color/blue/$value` is the same as `{color.blue}`. The `$value` is
//!   required, because `#/color/blue` is the token with all its properties.
//! - `#/color/blue/$value/components/0` is one part of the final value of
//!   `color.blue`. A token that uses this as its whole value needs a `$type`,
//!   on itself or a group around it.
//! - `#/color/blue/$type` and `#/color/blue/$description` also work.

mod parts;
mod place;
mod references;

pub use references::resolve;
