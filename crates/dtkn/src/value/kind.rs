//! A token's `$type`, and the parts that a value of each type has.

use serde_json::Value as Json;

/// Define an enum of names from one list, so that its variants, `ALL`, and
/// `name` always agree. Each variant is written as its name.
macro_rules! named {
    ($(#[$meta:meta])* $enum:ident { $($(#[$doc:meta])* $variant:ident => $name:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
        #[non_exhaustive]
        pub enum $enum {
            $($(#[$doc])* #[serde(rename = $name)] $variant,)+
        }

        impl $enum {
            /// Every one, in the order the specification lists them.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The name the specification uses.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }

        impl std::fmt::Display for $enum {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.name())
            }
        }
    };
}

pub(super) use named;

named! {
    /// A token's `$type`.
    Type {
        /// `color`: a color in a named color space.
        Color => "color",

        /// `dimension`: a length in pixels or root ems.
        Dimension => "dimension",

        /// `fontFamily`: a font name, or names in order of preference.
        FontFamily => "fontFamily",

        /// `fontWeight`: a weight from 1 to 1000, or a named weight.
        FontWeight => "fontWeight",

        /// `duration`: a length of time.
        Duration => "duration",

        /// `cubicBezier`: an easing curve.
        CubicBezier => "cubicBezier",

        /// `number`: a plain number.
        Number => "number",

        /// `strokeStyle`: a line style, or a dash pattern.
        StrokeStyle => "strokeStyle",

        /// `border`: a line's color, width, and style.
        Border => "border",

        /// `transition`: an animated change.
        Transition => "transition",

        /// `shadow`: one or more shadow layers.
        Shadow => "shadow",

        /// `gradient`: color stops along a gradient.
        Gradient => "gradient",

        /// `typography`: a font, size, weight, letter spacing, and line height.
        Typography => "typography",
    }
}

impl Type {
    /// The type with this name in `$type`, such as `fontFamily`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.name() == name)
    }
}

/// The parts of a value that have a type of their own, so each can be a
/// reference to a token. For shadows and gradients, these are the parts of one
/// item.
pub const fn parts(kind: Type) -> &'static [(&'static str, Type)] {
    match kind {
        Type::Border => &[
            ("color", Type::Color),
            ("width", Type::Dimension),
            ("style", Type::StrokeStyle),
        ],
        Type::Transition => &[
            ("duration", Type::Duration),
            ("delay", Type::Duration),
            ("timingFunction", Type::CubicBezier),
        ],
        Type::Shadow => &[
            ("color", Type::Color),
            ("offsetX", Type::Dimension),
            ("offsetY", Type::Dimension),
            ("blur", Type::Dimension),
            ("spread", Type::Dimension),
        ],
        Type::Gradient => &[("color", Type::Color), ("position", Type::Number)],
        Type::Typography => &[
            ("fontFamily", Type::FontFamily),
            ("fontSize", Type::Dimension),
            ("fontWeight", Type::FontWeight),
            ("letterSpacing", Type::Dimension),
            ("lineHeight", Type::Number),
        ],
        _ => &[],
    }
}

/// The places in a value that can each be a reference to a token: the parts of
/// an object, the items of a list of shadows or gradient stops, and the lengths
/// of a dash pattern. Each has its JSON Pointer, its type, and what is there.
///
/// A place can have places of its own, such as the `color` of a shadow in a
/// list.
pub fn places(kind: Type, value: &Json) -> Vec<(String, Type, &Json)> {
    let (list, at, item) = match (kind, value) {
        (Type::Shadow | Type::Gradient, Json::Array(items)) => (items, "", kind),
        (Type::StrokeStyle, _) => match value.get("dashArray") {
            Some(Json::Array(lengths)) => (lengths, "/dashArray", Type::Dimension),
            _ => return Vec::new(),
        },
        _ => {
            return parts(kind)
                .iter()
                .filter_map(|&(name, part)| Some((format!("/{name}"), part, value.get(name)?)))
                .collect();
        }
    };

    list.iter()
        .enumerate()
        .map(|(index, value)| (format!("{at}/{index}"), item, value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Type;

    #[test]
    fn names_round_trip() {
        for &kind in Type::ALL {
            assert_eq!(Type::from_name(kind.name()), Some(kind));
        }

        assert_eq!(Type::from_name("Color"), None);
    }
}
