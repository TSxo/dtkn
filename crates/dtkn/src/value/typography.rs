//! Font families, weights, and complete type styles.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;

use super::{Check, Dimension, finite, within};
use crate::path::reference;
use crate::pointer::join;

/// One font name, or several in order of preference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFamily(pub Vec<String>);

impl FontFamily {
    /// Check that there is at least one name, and that none is empty.
    pub(super) fn check(&self) -> Check {
        if self.0.is_empty() || self.0.iter().any(String::is_empty) {
            return Err("a font family needs at least one non-empty name".into());
        }

        Ok(())
    }
}

impl<'de> Deserialize<'de> for FontFamily {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Json::deserialize(deserializer)?;

        // The specification allows only names in a list. Without this check,
        // `{font.body}` would be read as the name of a font.
        if let Json::Array(names) = &json
            && let Some(path) = names.iter().find_map(reference)
        {
            let pointer = path
                .split('.')
                .fold("#".to_owned(), |pointer, name| join(&pointer, name));

            return Err(D::Error::custom(format!(
                "a list of fonts cannot contain {{{path}}}; to use a name from another token, \
                 write {{ \"$ref\": \"{pointer}/$value\" }}"
            )));
        }

        match json {
            Json::String(name) => Ok(Self(vec![name])),
            Json::Array(_) => Vec::deserialize(json).map(Self).map_err(D::Error::custom),
            _ => Err(D::Error::custom(format!(
                "a font family must be a name or a list of names, not {json}"
            ))),
        }
    }
}

/// Written as a string if there is one name, and as a list if there are more.
impl Serialize for FontFamily {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [name] => serializer.serialize_str(name),
            names => names.serialize(serializer),
        }
    }
}

/// A font weight from 1 to 1000, or a named weight.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum FontWeight {
    /// A numeric weight, such as 400 for normal.
    Number(#[serde(serialize_with = "super::number::write")] f64),

    /// A named weight, such as `bold`.
    Named(WeightName),
}

impl FontWeight {
    /// The weight as a number. The specification gives a number for each name.
    #[must_use]
    pub const fn value(&self) -> f64 {
        match self {
            Self::Number(weight) => *weight,
            Self::Named(name) => name.value(),
        }
    }

    /// Check that the weight, named or numeric, is from 1 to 1000.
    pub(super) fn check(&self) -> Check {
        within(self.value(), 1.0, 1000.0, "a font weight")
    }
}

impl<'de> Deserialize<'de> for FontWeight {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Json::deserialize(deserializer)?;

        match &json {
            Json::Number(number) => number
                .as_f64()
                .map(Self::Number)
                .ok_or_else(|| D::Error::custom(format!("{number} is not a finite number"))),
            Json::String(_) => WeightName::deserialize(json)
                .map(Self::Named)
                .map_err(D::Error::custom),
            _ => Err(D::Error::custom(format!(
                "a font weight must be a number or a name, not {json}"
            ))),
        }
    }
}

/// A named font weight. Some have more than one name.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeightName {
    /// `thin` or `hairline`: 100.
    #[serde(alias = "hairline")]
    Thin,

    /// `extra-light` or `ultra-light`: 200.
    #[serde(alias = "ultra-light")]
    ExtraLight,

    /// `light`: 300.
    Light,

    /// `normal`, `regular`, or `book`: 400.
    #[serde(alias = "regular", alias = "book")]
    Normal,

    /// `medium`: 500.
    Medium,

    /// `semi-bold` or `demi-bold`: 600.
    #[serde(alias = "demi-bold")]
    SemiBold,

    /// `bold`: 700.
    Bold,

    /// `extra-bold` or `ultra-bold`: 800.
    #[serde(alias = "ultra-bold")]
    ExtraBold,

    /// `black` or `heavy`: 900.
    #[serde(alias = "heavy")]
    Black,

    /// `extra-black` or `ultra-black`: 950.
    #[serde(alias = "ultra-black")]
    ExtraBlack,
}

impl WeightName {
    /// The numeric weight this name stands for.
    #[must_use]
    pub const fn value(self) -> f64 {
        match self {
            Self::Thin => 100.0,
            Self::ExtraLight => 200.0,
            Self::Light => 300.0,
            Self::Normal => 400.0,
            Self::Medium => 500.0,
            Self::SemiBold => 600.0,
            Self::Bold => 700.0,
            Self::ExtraBold => 800.0,
            Self::Black => 900.0,
            Self::ExtraBlack => 950.0,
        }
    }
}

/// A complete type style.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    expecting = "typography: an object with fontFamily, fontSize, fontWeight, letterSpacing, and lineHeight"
)]
pub struct Typography {
    /// The font.
    pub font_family: FontFamily,

    /// The font size.
    pub font_size: Dimension,

    /// The font weight.
    pub font_weight: FontWeight,

    /// Extra space between letters.
    pub letter_spacing: Dimension,

    /// The line height, as a multiple of the font size.
    #[serde(
        deserialize_with = "super::number",
        serialize_with = "super::number::write"
    )]
    pub line_height: f64,
}

impl Typography {
    /// Check every part of the type style.
    pub(super) fn check(&self) -> Check {
        self.font_family.check()?;
        self.font_size.check()?;
        self.font_weight.check()?;
        self.letter_spacing.check()?;

        finite(self.line_height, "a line height")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_support::{decoded, rejected};
    use crate::value::{Type, Value};

    #[test]
    fn reads_every_alias_the_specification_lists() {
        let aliases = [
            ("hairline", WeightName::Thin),
            ("ultra-light", WeightName::ExtraLight),
            ("regular", WeightName::Normal),
            ("book", WeightName::Normal),
            ("demi-bold", WeightName::SemiBold),
            ("ultra-bold", WeightName::ExtraBold),
            ("heavy", WeightName::Black),
            ("ultra-black", WeightName::ExtraBlack),
        ];

        for (alias, name) in aliases {
            let weight = decoded(Type::FontWeight, &json!(alias));

            assert_eq!(
                weight,
                Value::FontWeight(FontWeight::Named(name)),
                "{alias}"
            );
        }
    }

    #[test]
    fn rejects_weights_out_of_range_or_in_another_case() {
        assert_eq!(
            rejected(Type::FontWeight, &json!(1001)),
            "a font weight must be from 1 to 1000"
        );

        assert!(rejected(Type::FontWeight, &json!("Bold")).starts_with("unknown variant `Bold`"));
    }

    #[test]
    fn rejects_a_reference_in_a_list_of_fonts() {
        assert_eq!(
            rejected(Type::FontFamily, &json!(["{font.body}", "serif"])),
            "a list of fonts cannot contain {font.body}; to use a name from another token, write \
             { \"$ref\": \"#/font/body/$value\" }"
        );

        // A pointer escapes `/` in a name.
        assert!(
            rejected(Type::FontFamily, &json!(["{font.on a/b}"]))
                .contains("\"#/font/on a~1b/$value\"")
        );
    }

    #[test]
    fn reads_one_family_name_as_a_list() {
        assert_eq!(
            decoded(Type::FontFamily, &json!("Inter")),
            Value::FontFamily(FontFamily(vec!["Inter".to_owned()]))
        );

        assert_eq!(
            rejected(Type::FontFamily, &json!([])),
            "a font family needs at least one non-empty name"
        );
    }
}
