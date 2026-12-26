//! Read JSON into Rust types, and accept only the form that the specification
//! gives.
//!
//! serde is more lenient than the specification. It also reads a struct from a
//! list, such as `[16, "px"]` for a dimension, an enum from an object, such as
//! `{ "px": null }` for a unit, and an optional field from `null`. Here, these
//! are errors. Error messages are the same as serde's.

use serde::de::value::{MapDeserializer, SeqDeserializer};
use serde::de::{Deserializer, Error as _, IntoDeserializer, Unexpected, Visitor};
use serde::{Deserialize, forward_to_deserialize_any};
use serde_json::{Error, Value as Json};

/// Read `json` as a `T`.
pub fn read<'a, T: Deserialize<'a>>(json: &'a Json) -> Result<T, Error> {
    T::deserialize(Strict(json))
}

/// A JSON value to read strictly.
#[derive(Clone, Copy)]
struct Strict<'a>(&'a Json);

impl<'a> IntoDeserializer<'a, Error> for Strict<'a> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Strict<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Json::Array(items) => {
                let mut rest = SeqDeserializer::new(items.iter().map(Self));
                let value = visitor.visit_seq(&mut rest)?;

                if rest.end().is_err() {
                    return Err(Error::invalid_length(
                        items.len(),
                        &"fewer elements in array",
                    ));
                }

                Ok(value)
            }
            Json::Object(object) => visitor.visit_map(MapDeserializer::new(
                object
                    .iter()
                    .map(|(key, value)| (key.as_str(), Self(value))),
            )),
            json => json.deserialize_any(visitor),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.0 {
            Json::Array(_) => Err(Error::invalid_type(Unexpected::Seq, &visitor)),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.0 {
            Json::String(name) => visitor.visit_enum(name.as_str().into_deserializer()),
            _ => self.deserialize_any(visitor),
        }
    }

    // A field that is left out never gets here, so this one has a value.
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
        byte_buf unit unit_struct seq tuple tuple_struct map identifier ignored_any
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::test_support::{black, px, rejected};
    use crate::value::Type;

    #[test]
    fn rejects_a_list_where_an_object_belongs() {
        assert_eq!(
            rejected(Type::Dimension, &json!([16, "px"])),
            "invalid type: sequence, expected a dimension: an object with value and unit"
        );

        assert_eq!(
            rejected(
                Type::Border,
                &json!({ "color": black(), "width": [1, "px"], "style": "solid" })
            ),
            "invalid type: sequence, expected a dimension: an object with value and unit"
        );

        // These are read in two steps, so check that both are strict.
        assert_eq!(
            rejected(
                Type::StrokeStyle,
                &json!({ "dashArray": [[1, "px"]], "lineCap": "round" })
            ),
            "invalid type: sequence, expected a dimension: an object with value and unit"
        );

        assert_eq!(
            rejected(
                Type::Shadow,
                &json!([[black(), px(0.0), px(0.0), px(0.0), px(0.0), false]])
            ),
            "invalid type: sequence, expected a shadow: an object with color, offsetX, offsetY, \
             blur, and spread"
        );
    }

    #[test]
    fn rejects_an_object_where_a_name_belongs() {
        let unit = json!({ "value": 16, "unit": { "px": null } });

        assert_eq!(
            rejected(Type::Dimension, &unit),
            "invalid type: map, expected enum DimensionUnit"
        );
    }

    #[test]
    fn rejects_null_for_an_optional_field() {
        let color = json!({ "colorSpace": "srgb", "components": [0, 0, 0], "hex": null });

        assert_eq!(
            rejected(Type::Color, &color),
            "invalid type: null, expected a string"
        );
    }

    #[test]
    fn says_when_a_list_is_too_long() {
        let color = json!({ "colorSpace": "srgb", "components": [0, 0, 0, 0] });

        assert_eq!(
            rejected(Type::Color, &color),
            "invalid length 4, expected fewer elements in array"
        );
    }
}
