//! Find keys that are written twice in the same object. JSON keeps only the
//! last one.

use crate::error::Problem;
use crate::lint::Rule;
use crate::position;

/// A note for each key in `text` that the same object has again later. The note
/// is at the earlier one. Only looks inside the member at `under`, and paths
/// start from there.
pub fn repeated_keys(text: &str, under: &[String]) -> Vec<Problem> {
    position::Positions::new(text)
        .repeated()
        .filter(|(segments, _)| segments.starts_with(under))
        .map(|(segments, position)| repeated_key(&segments[under.len()..]).placed(position))
        .collect()
}

/// A note for each repeated key in `text`, a resolver document. `inline` lists
/// where tokens are written in it. Paths inside one of those start from there,
/// as they do for tokens in a file.
pub fn repeated_in_resolver(text: &str, inline: &[&[String]]) -> Vec<Problem> {
    position::Positions::new(text)
        .repeated()
        .map(|(segments, position)| {
            let start = inline
                .iter()
                .filter(|place| segments.len() > place.len() && segments.starts_with(place))
                .map(|place| place.len())
                .max()
                .unwrap_or(0);

            repeated_key(&segments[start..]).placed(position)
        })
        .collect()
}

/// A note about a repeated key. It names the token or group that the key is in,
/// and the part of it.
fn repeated_key(segments: &[String]) -> Problem {
    let names = segments
        .iter()
        .take_while(|segment| !segment.starts_with('$') || *segment == "$root")
        .count();

    let (names, within) = segments.split_at(names);

    let what = if within.is_empty() {
        "this key".to_owned()
    } else {
        within.join(".")
    };

    Problem::note(
        &names.join("."),
        within.to_vec(),
        Rule::DuplicateKey,
        format!("{what} is written again later; only the last is kept, so this one is dropped"),
    )
}

#[cfg(test)]
mod tests {
    use super::repeated_keys;

    #[test]
    fn notes_each_earlier_writing_of_a_key_under_a_path() {
        let text = r#"{
            "space": { "$type": "dimension", "$type": "dimension" },
            "color": { "accent": {}, "accent": {} }
        }"#;

        let shown = |under: &[&str]| {
            let under: Vec<String> = under.iter().map(|&segment| segment.to_owned()).collect();

            repeated_keys(text, &under)
                .iter()
                .map(|note| {
                    format!(
                        "{} {}",
                        note.position().map_or(0, |at| at.line),
                        note.unplaced()
                    )
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            shown(&[]),
            [
                "2 space: $type is written again later; only the last is kept, so this one is \
                 dropped",
                "3 color.accent: this key is written again later; only the last is kept, so this \
                 one is dropped",
            ]
        );

        assert_eq!(
            shown(&["color"]),
            [
                "3 accent: this key is written again later; only the last is kept, so this one is \
                 dropped"
            ]
        );
    }
}
