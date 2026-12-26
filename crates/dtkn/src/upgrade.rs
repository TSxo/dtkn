//! Convert values from drafts before 2025.10.
//!
//! Earlier drafts used strings for some values: a hex code for a color, such as
//! `"#0066ff"`, and a number with a unit for a dimension or duration, such as
//! `"16px"` or `"200ms"`. In 2025.10 these are objects. This module replaces
//! each string with the object it stands for, in whole values and in parts,
//! such as the `color` of a shadow.
//!
//! A value is converted only if the token's type comes from its own `$type` or
//! from a group around it. If the type comes only from a reference or
//! `$extends`, the value is left alone. So are references, other strings, and
//! values that are already in the 2025.10 form.

use serde_json::{Map, Number, Value as Json};

use crate::error::{Code, Error, Problem};
use crate::json::{Object, is_token, without_mark};
use crate::lint::repeated_keys;
use crate::path::{self, child, reference};
use crate::value::color::hex;
use crate::value::{Type, parts};

/// The result of [`upgrade()`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Upgrade {
    /// The converted document, as JSON indented by two spaces.
    pub text: String,

    /// Each value that was converted, with its position in the original text.
    /// Empty if nothing needed to change.
    pub changes: Vec<Problem>,

    /// Each key that was dropped because the same object has it again later.
    /// JSON keeps only the last one.
    pub repeated: Vec<Problem>,
}

/// Convert a document written for a draft before 2025.10.
///
/// Earlier drafts wrote some values as strings, which 2025.10 writes as
/// objects:
///
/// - A hex color, such as `"#0066ff"`, becomes an sRGB color. The hex code is
///   kept as a fallback.
/// - A number with a unit, such as `"16px"` or `"200ms"`, becomes an object
///   with a value and a unit.
///
/// Parts of larger values, such as the color of a border, are converted too.
///
/// ```
/// let old = r#"{ "space": { "$type": "dimension", "small": { "$value": "4px" } } }"#;
///
/// let upgrade = dtkn::upgrade(old)?;
///
/// assert_eq!(upgrade.changes.len(), 1);
/// assert!(dtkn::parse(&upgrade.text).is_ok());
/// # Ok::<(), dtkn::Error>(())
/// ```
///
/// The type has to come from the token's own `$type` or a group around it. If
/// it comes only from a reference or `$extends`, the value is left as it is.
///
/// The result isn't checked for other mistakes. To do that,
/// [`parse`](crate::parse()) it.
///
/// # Errors
///
/// Fails if the text isn't a JSON object.
pub fn upgrade(text: &str) -> Result<Upgrade, Error> {
    let text = without_mark(text);

    let json: serde_json::Value =
        serde_json::from_str(text).map_err(|error| Error::syntax(text, &error))?;

    let Some(root) = json.as_object() else {
        return Err(Error::new("", "the document must be a JSON object"));
    };

    let (upgraded, changes) = document(root);
    let repeated = repeated_keys(text, &[]);

    Ok(Upgrade {
        text: format!("{:#}\n", serde_json::Value::Object(upgraded)),
        changes: Problem::place_all(changes, |error| error.place_in(text, path::names)),
        repeated,
    })
}

/// A string from an earlier draft, and its place in a value.
pub struct Found {
    /// The keys and array indices that lead to the string.
    pub within: Vec<String>,

    /// The string as written.
    pub written: String,
}

/// Convert every value from an earlier draft. Returns the new document and a
/// note for each value, without a file or position.
pub fn document(root: &Object) -> (Object, Vec<Problem>) {
    let mut notes = Vec::new();
    let upgraded = group(root, "", None, &mut notes);

    (upgraded, notes)
}

/// Convert the strings from an earlier draft in `json`, a value of type `kind`.
/// `None` if there are none.
pub fn value(kind: Type, json: &Json) -> Option<(Json, Vec<Found>)> {
    let mut found = Vec::new();
    let upgraded = convert(kind, json, &mut Vec::new(), &mut found)?;

    Some((upgraded, found))
}

/// A note about one converted string.
pub fn note(path: &str, found: Found) -> Problem {
    let Found { within, written } = found;
    let mut at = vec!["$value".to_owned()];
    at.extend(within);

    Problem::note(
        path,
        at,
        Code::EarlierDraft,
        format!("rewrote \"{written}\" from an earlier draft"),
    )
}

/// Convert every value in the group `object`, adding a note for each to
/// `notes`. `inherited` is the type from the groups around it.
fn group(object: &Object, path: &str, inherited: Option<Type>, notes: &mut Vec<Problem>) -> Object {
    let kind = own_type(object).or(inherited);
    let mut upgraded = object.clone();

    for (name, member) in object {
        if name.starts_with('$') && name != "$root" {
            continue;
        }

        let Json::Object(inner) = member else {
            continue;
        };

        let at = child(path, name);

        let member = if is_token(inner) {
            token(inner, &at, kind, notes)
        } else {
            group(inner, &at, kind, notes)
        };

        upgraded.insert(name.clone(), Json::Object(member));
    }

    upgraded
}

/// Convert the value of the token `object`, adding a note for each change to
/// `notes`. `inherited` is the type from the groups around it.
fn token(object: &Object, path: &str, inherited: Option<Type>, notes: &mut Vec<Problem>) -> Object {
    let mut upgraded = object.clone();
    let kind = own_type(object).or(inherited);

    if let (Some(kind), Some(json)) = (kind, object.get("$value"))
        && let Some((json, found)) = value(kind, json)
    {
        upgraded.insert("$value".to_owned(), json);
        notes.extend(found.into_iter().map(|found| note(path, found)));
    }

    upgraded
}

/// The type in an object's own `$type`, if it has a valid one.
fn own_type(object: &Object) -> Option<Type> {
    object
        .get("$type")
        .and_then(Json::as_str)
        .and_then(Type::from_name)
}

/// Convert the strings from an earlier draft in a value. `None` if there are
/// none. `at` is the path from the token's value to `json`.
fn convert(kind: Type, json: &Json, at: &mut Vec<String>, found: &mut Vec<Found>) -> Option<Json> {
    if reference(json).is_some() {
        return None;
    }

    match (kind, json) {
        (Type::Color, Json::String(text)) => leaf(text, color(text), at, found),
        (Type::Dimension, Json::String(text)) => {
            leaf(text, measure(text, &["px", "rem"]), at, found)
        }
        (Type::Duration, Json::String(text)) => leaf(text, measure(text, &["ms", "s"]), at, found),
        (Type::StrokeStyle, Json::Object(object)) => {
            let Some(Json::Array(lengths)) = object.get("dashArray") else {
                return None;
            };

            at.push("dashArray".to_owned());
            let lengths = items(Type::Dimension, lengths, at, found);
            at.pop();

            let mut object = object.clone();
            object.insert("dashArray".to_owned(), lengths?);

            Some(Json::Object(object))
        }
        (Type::Shadow | Type::Gradient, Json::Array(layers)) => items(kind, layers, at, found),
        (_, Json::Object(object)) => fields(object, kind, at, found),
        _ => None,
    }
}

/// Convert the parts of an object. `None` if nothing changes. `at` is the place
/// of the object.
fn fields(
    object: &Map<String, Json>,
    kind: Type,
    at: &mut Vec<String>,
    found: &mut Vec<Found>,
) -> Option<Json> {
    let mut upgraded = object.clone();
    let mut changed = false;

    for &(name, kind) in parts(kind) {
        let Some(part) = object.get(name) else {
            continue;
        };

        at.push(name.to_owned());

        if let Some(part) = convert(kind, part, at, found) {
            upgraded.insert(name.to_owned(), part);
            changed = true;
        }

        at.pop();
    }

    changed.then_some(Json::Object(upgraded))
}

/// Convert the items of a list, such as the layers of a shadow. `None` if
/// nothing changes. `kind` is the type of each item.
fn items(kind: Type, list: &[Json], at: &mut Vec<String>, found: &mut Vec<Found>) -> Option<Json> {
    let mut changed = false;
    let mut upgraded = Vec::with_capacity(list.len());

    for (index, item) in list.iter().enumerate() {
        at.push(index.to_string());

        let item = convert(kind, item, at, found);

        at.pop();
        changed |= item.is_some();
        upgraded.push(item.unwrap_or_else(|| list[index].clone()));
    }

    changed.then_some(Json::Array(upgraded))
}

/// If a string was converted, add its place to `found`. Returns `upgraded`.
fn leaf(text: &str, upgraded: Option<Json>, at: &[String], found: &mut Vec<Found>) -> Option<Json> {
    let upgraded = upgraded?;

    found.push(Found { within: at.to_vec(), written: text.to_owned() });

    Some(upgraded)
}

/// Convert a hex color to an sRGB color that keeps the six-digit hex code.
/// Accepts `#rgb`, `#rgba`, `#rrggbb`, and `#rrggbbaa`.
fn color(text: &str) -> Option<Json> {
    let (rgb, alpha) = hex::rgba(text)?;
    let [red, green, blue] = rgb;
    let unit = |byte: u8| Number::from_f64(f64::from(byte) / 255.0).map(Json::Number);

    let mut object = Map::new();
    object.insert("colorSpace".to_owned(), Json::from("srgb"));

    object.insert(
        "components".to_owned(),
        Json::Array(vec![unit(red)?, unit(green)?, unit(blue)?]),
    );

    if let Some(alpha) = alpha.filter(|&alpha| alpha != u8::MAX) {
        object.insert("alpha".to_owned(), unit(alpha)?);
    }

    object.insert("hex".to_owned(), Json::from(hex::write(rgb)));

    Some(Json::Object(object))
}

/// Convert a string such as `16px` to an object with a value and a unit. A
/// whole number stays whole. `units` are tried in order, so `ms` must come
/// before `s`.
fn measure(text: &str, units: &[&str]) -> Option<Json> {
    let (number, unit) = units
        .iter()
        .find_map(|unit| text.strip_suffix(unit).map(|number| (number, *unit)))?;

    // CSS allows numbers such as `.5rem`, but JSON needs a digit first.
    let number = match number.split_once('.') {
        Some(("", fraction)) => format!("0.{fraction}"),
        Some(("-", fraction)) => format!("-0.{fraction}"),
        _ => number.to_owned(),
    };

    let number: Number = serde_json::from_str(&number).ok()?;

    let mut object = Map::new();
    object.insert("value".to_owned(), Json::Number(number));
    object.insert("unit".to_owned(), Json::from(unit));

    Some(Json::Object(object))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::upgrade;
    use crate::test_support::{EARLIER, places};

    #[test]
    fn rewrites_a_document_keeping_its_order_and_what_needs_no_change() {
        let upgraded = upgrade(EARLIER).expect("is JSON");
        let again = upgrade(&upgraded.text).expect("is JSON");

        let keys: Vec<&str> = upgraded
            .text
            .lines()
            .filter_map(|line| line.strip_prefix("  \""))
            .collect();

        assert_eq!(
            places(&upgraded.changes),
            ["2:32: brand", "3:34: gap", "4:48: fade"]
        );

        assert!(
            keys[0].starts_with("brand")
                && keys[1].starts_with("gap")
                && keys[2].starts_with("fade")
        );

        assert_eq!(again.changes, []);
        assert_eq!(again.text, upgraded.text);
    }

    #[test]
    fn notes_each_key_written_twice_where_it_is_dropped() {
        let text = r#"{
  "gap": { "$type": "dimension", "$value": { "value": 4, "unit": "px", "unit": "px" } },
  "gap": { "$type": "dimension", "$value": { "value": 8, "unit": "px", "unit": "rem" } }
}"#;

        let upgraded = upgrade(text).expect("is JSON");
        let notes: Vec<String> = upgraded.repeated.iter().map(ToString::to_string).collect();

        assert_eq!(
            notes,
            [
                "2:3: gap: this key is written again later; only the last is kept, so this one \
                 is dropped",
                "3:58: gap: $value.unit is written again later; only the last is kept, so this \
                 one is dropped",
            ]
        );
    }

    use super::{document, value};
    use crate::value::Type;

    fn upgraded(kind: Type, json: &serde_json::Value) -> Option<serde_json::Value> {
        value(kind, json).map(|(json, _)| json)
    }

    #[test]
    fn rewrites_hex_colors_as_srgb_with_their_hex() {
        assert_eq!(
            upgraded(Type::Color, &json!("#0066FF")),
            Some(json!({ "colorSpace": "srgb", "components": [0.0, 0.4, 1.0], "hex": "#0066ff" }))
        );

        assert_eq!(
            upgraded(Type::Color, &json!("#f008")),
            Some(json!({
                "colorSpace": "srgb",
                "components": [1.0, 0.0, 0.0],
                "alpha": 136.0 / 255.0,
                "hex": "#ff0000",
            }))
        );

        assert_eq!(upgraded(Type::Color, &json!("rgb(0, 0, 0)")), None);
        assert_eq!(upgraded(Type::Color, &json!("#12345")), None);
    }

    #[test]
    fn rewrites_lengths_and_durations_keeping_the_number_written() {
        assert_eq!(
            upgraded(Type::Dimension, &json!("16px")),
            Some(json!({ "value": 16, "unit": "px" }))
        );

        assert_eq!(
            upgraded(Type::Dimension, &json!("-1.5rem")),
            Some(json!({ "value": -1.5, "unit": "rem" }))
        );

        assert_eq!(
            upgraded(Type::Duration, &json!("200ms")),
            Some(json!({ "value": 200, "unit": "ms" }))
        );

        assert_eq!(
            upgraded(Type::Duration, &json!("0.2s")),
            Some(json!({ "value": 0.2, "unit": "s" }))
        );

        assert_eq!(
            upgraded(Type::Dimension, &json!(".5rem")),
            Some(json!({ "value": 0.5, "unit": "rem" }))
        );

        assert_eq!(upgraded(Type::Dimension, &json!("2em")), None);
        assert_eq!(upgraded(Type::Dimension, &json!("{space.small}")), None);
    }

    #[test]
    fn rewrites_the_parts_of_composite_values_and_says_where() {
        let shadow = json!([
            { "color": "#000", "offsetX": "0px", "offsetY": "{space.one}", "blur": "4px", "spread": 0 },
        ]);

        let (upgraded, found) = value(Type::Shadow, &shadow).expect("parts are rewritten");
        let places: Vec<Vec<String>> = found.into_iter().map(|found| found.within).collect();

        assert_eq!(
            upgraded,
            json!([{
                "color": { "colorSpace": "srgb", "components": [0.0, 0.0, 0.0], "hex": "#000000" },
                "offsetX": { "value": 0, "unit": "px" },
                "offsetY": "{space.one}",
                "blur": { "value": 4, "unit": "px" },
                "spread": 0,
            }])
        );

        assert_eq!(
            places,
            [["0", "color"], ["0", "offsetX"], ["0", "blur"]]
                .map(|place| place.map(String::from).to_vec())
        );
    }

    #[test]
    fn follows_types_set_by_groups_and_leaves_untyped_values() {
        let root = json!({
            "space": { "$type": "dimension", "small": { "$value": "4px" } },
            "loose": { "$value": "4px" },
            "fast": { "$type": "duration", "$value": { "value": 100, "unit": "ms" } },
        });

        let serde_json::Value::Object(root) = root else {
            unreachable!()
        };

        let (upgraded, notes) = document(&root);
        let paths: Vec<&str> = notes.iter().map(crate::Problem::path).collect();

        assert_eq!(
            upgraded["space"]["small"]["$value"],
            json!({ "value": 4, "unit": "px" })
        );

        assert_eq!(upgraded["loose"]["$value"], json!("4px"));
        assert_eq!(paths, ["space.small"]);
    }
}
