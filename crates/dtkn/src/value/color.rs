//! Colors, in the color spaces of the DTCG color module.

mod component;
pub mod convert;
pub mod hex;
mod space;
mod value;

pub use component::Component;
pub use space::ColorSpace;
pub use value::Color;
