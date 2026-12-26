//! Write tokens as CSS custom properties.
//!
//! Each token becomes a property named after its path, so `color.accent`
//! becomes `--color-accent`. A group's `$root` token takes the name of the
//! group.
//!
//! A reference to another token becomes `var()`. This also works inside a
//! value, such as `1px solid var(--palette-gray-900)`.
//!
//! A blank line separates the tokens of one group from those of the next. Each
//! type style is also set apart, because it becomes several properties.
//!
//! [`light_dark`] writes a light and a dark theme in one rule, with CSS's
//! `light-dark()` function.
//!
//! Some values need explaining:
//!
//! - **Colors** stay in the color space they were written in, such as
//!   `oklch(0.7 0.1 250)`.
//! - **Type styles** become five properties, such as `--heading-font-size`,
//!   because CSS has no variable that can hold a whole type style.
//! - **Gradients** become a list of color stops, to use inside a function such
//!   as `linear-gradient(90deg, var(--fade))`.
//! - **Dash patterns** become `dashed`, because CSS can't draw an exact
//!   pattern.

mod expression;
mod rule;
mod stylesheet;
mod value;

pub use rule::property;
pub(crate) use rule::{Rule, TypographyPart, rule};
pub use stylesheet::{Options, light_dark, stylesheet};
pub(crate) use value::{Form, Part};
