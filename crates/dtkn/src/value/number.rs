//! Read and write JSON numbers. When reading, messages say that something is
//! not a number, without mentioning Rust's `f64`. When writing, whole numbers
//! have no decimal point.

use std::fmt;

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};

/// Read a JSON number, for serde's `deserialize_with`.
pub(super) fn number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    deserializer.deserialize_f64(NumberVisitor)
}

/// Read the four numbers of a cubic Bézier curve, for serde's
/// `deserialize_with`.
pub(super) fn numbers<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f64; 4], D::Error> {
    let numbers = <[Number; 4]>::deserialize(deserializer)?;

    Ok(numbers.map(|Number(value)| value))
}

/// Write a number, for serde's `serialize_with`. A whole number has no decimal
/// point, such as `16`, unless it is too large to be read back exactly.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes fields by reference"
)]
pub(super) fn write<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    // From here on, a whole number may not be read back exactly.
    const EXACT: f64 = 9_007_199_254_740_992.0;

    if value.fract() == 0.0 && value.abs() < EXACT {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a whole number below 2^53 converts exactly"
        )]
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

/// Write the four numbers of a cubic Bézier curve, for serde's
/// `serialize_with`.
pub(super) fn write_all<S: Serializer>(
    values: &[f64; 4],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    values.map(Number).serialize(serializer)
}

/// A JSON number, read with [`number()`] and written with [`write()`].
#[derive(Deserialize, Serialize)]
struct Number(#[serde(deserialize_with = "number", serialize_with = "write")] f64);

/// Reads a JSON number. If it finds something else, the message says what.
struct NumberVisitor;

#[expect(
    clippy::cast_precision_loss,
    reason = "a JSON integer beyond 2^53 reads as the nearest number, as other JSON tools read it"
)]
impl Visitor<'_> for NumberVisitor {
    type Value = f64;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a number")
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<f64, E> {
        Ok(value)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<f64, E> {
        Ok(value as f64)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<f64, E> {
        Ok(value as f64)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Number;

    #[test]
    fn reads_any_json_number_and_names_what_else_it_finds() {
        let read = |json| serde_json::from_value::<Number>(json).map(|Number(value)| value);

        assert_eq!(read(json!(4)).ok(), Some(4.0));
        assert_eq!(read(json!(-0.5)).ok(), Some(-0.5));

        assert_eq!(
            read(json!("4")).map_err(|error| error.to_string()),
            Err("invalid type: string \"4\", expected a number".to_owned())
        );
    }

    #[test]
    fn writes_whole_numbers_as_integers() {
        let written = |value| serde_json::to_string(&Number(value)).expect("writes");

        assert_eq!(written(16.0), "16");
        assert_eq!(written(-2.0), "-2");
        assert_eq!(written(0.5), "0.5");
        assert_eq!(written(9_007_199_254_740_992.0), "9007199254740992.0");
    }
}
