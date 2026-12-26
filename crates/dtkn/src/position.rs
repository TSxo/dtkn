//! Find the line and column of each member in a JSON text.
//!
//! Only needed when there is a problem to report. The text is then scanned
//! once, to record where each key and array item starts. It has already been
//! parsed, so it is known to be valid JSON.

use std::collections::HashMap;

/// A place in a text. Both numbers start from 1, and the column counts
/// characters, not bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position {
    /// The line, from 1.
    pub line: usize,

    /// The character in the line, from 1.
    pub column: usize,
}

/// Where each member of a JSON text is.
pub struct Positions<'t> {
    /// The lines of the text.
    lines: Lines<'t>,

    /// The whole document.
    root: Node,

    /// The path and byte offset of each repeated key that the parser drops.
    repeated: Vec<(Vec<String>, usize)>,
}

/// A key or array item.
struct Node {
    /// Its byte offset.
    offset: usize,

    /// The keys or items in its value.
    inside: Nodes,
}

/// Keys or array items by name or index. For a repeated key, this has the last
/// one, which is the one the parser keeps.
type Nodes = HashMap<String, Node>;

impl<'t> Positions<'t> {
    /// Scan a valid JSON text.
    pub fn new(text: &'t str) -> Self {
        let mut scanner = Scanner {
            text,
            at: 0,
            path: Vec::new(),
            repeated: Vec::new(),
        };

        let inside = scanner.value();

        Self {
            lines: Lines::new(text),
            root: Node { offset: 0, inside },
            repeated: scanner.repeated,
        }
    }

    /// The path and position of each key that the same object has again later,
    /// in the order written. The parser drops these.
    pub fn repeated(&self) -> impl Iterator<Item = (&[String], Position)> {
        self.repeated
            .iter()
            .map(|(path, offset)| (path.as_slice(), self.lines.at(*offset)))
    }

    /// The position of the member at `segments`. If it is not in the text, such
    /// as one copied by `$extends`, this is the closest parent that is. `None`
    /// for the whole document.
    ///
    /// A token can have a `$ref` in place of its `$value`, so if there is no
    /// `$value`, this is the `$ref`.
    pub fn find<S: AsRef<str>>(&self, segments: &[S]) -> Option<Position> {
        let mut node = &self.root;
        let mut offset = None;

        for segment in segments {
            let inner = match segment.as_ref() {
                "$value" => node
                    .inside
                    .get("$value")
                    .or_else(|| node.inside.get("$ref")),
                name => node.inside.get(name),
            };

            let Some(inner) = inner else {
                break;
            };

            node = inner;
            offset = Some(node.offset);
        }

        offset.map(|offset| self.lines.at(offset))
    }
}

/// The lines of a text, for converting byte offsets to positions.
pub struct Lines<'t> {
    /// The text.
    text: &'t str,

    /// The byte offset at which each line starts.
    starts: Vec<usize>,
}

impl<'t> Lines<'t> {
    /// The lines of `text`.
    pub fn new(text: &'t str) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(offset, _)| offset + 1))
            .collect();

        Self { text, starts }
    }

    /// Convert a byte offset to a position.
    fn at(&self, offset: usize) -> Position {
        let line = self.starts.partition_point(|&start| start <= offset);
        let start = self.starts[line - 1];
        let column = self.text[start..offset].chars().count() + 1;

        Position { line, column }
    }

    /// Convert the JSON parser's line and column to a position. The parser
    /// counts the column in bytes. A place past the end of the text becomes the
    /// end.
    pub fn of_bytes(&self, line: usize, column: usize) -> Position {
        let start = self.starts[line.clamp(1, self.starts.len()) - 1];
        let mut offset = (start + column.saturating_sub(1)).min(self.text.len());

        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }

        self.at(offset)
    }
}

/// Reads through a valid JSON text and records where each member starts.
struct Scanner<'t> {
    /// The text, which is valid JSON.
    text: &'t str,

    /// The current byte offset.
    at: usize,

    /// The keys and indices that lead to the current value.
    path: Vec<String>,

    /// The path and byte offset of each repeated key that the parser drops.
    repeated: Vec<(Vec<String>, usize)>,
}

impl Scanner<'_> {
    /// The byte at the current offset, if there is one.
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Skip whitespace.
    fn space(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    /// Scan the value that starts here. Returns what is inside it.
    fn value(&mut self) -> Nodes {
        self.space();

        match self.peek() {
            Some(b'{') => return self.object(),
            Some(b'[') => return self.array(),
            Some(b'"') => self.string(),
            Some(_) => {
                // A number, `true`, `false`, or `null`.
                self.at += 1;

                while self.peek().is_some_and(|byte| {
                    !matches!(byte, b',' | b'}' | b']') && !byte.is_ascii_whitespace()
                }) {
                    self.at += 1;
                }
            }
            None => {}
        }

        Nodes::new()
    }

    /// Scan the object that starts here.
    fn object(&mut self) -> Nodes {
        let mut members = Nodes::new();
        self.at += 1;

        loop {
            self.space();

            match self.peek() {
                Some(b'"') => {
                    let start = self.at;
                    self.string();

                    // The parser has already accepted this key, so it can be
                    // decoded.
                    let key: String =
                        serde_json::from_str(&self.text[start..self.at]).unwrap_or_default();

                    self.space();
                    self.at += 1; // The colon.
                    self.member(key, start, &mut members);
                }
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return members;
                }
                _ => return members,
            }
        }
    }

    /// Scan the array that starts here.
    fn array(&mut self) -> Nodes {
        let mut items = Nodes::new();
        self.at += 1;

        loop {
            self.space();

            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return items;
                }
                Some(b'}' | b':') | None => return items,
                Some(_) => self.member(items.len().to_string(), self.at, &mut items),
            }
        }
    }

    /// Scan the value of a key or array item, and add it to `members`. The key
    /// or item starts at `offset`.
    fn member(&mut self, name: String, offset: usize, members: &mut Nodes) {
        self.path.push(name.clone());

        if let Some(earlier) = members.get(&name) {
            // The earlier value is dropped with everything in it, so forget the
            // repeated keys inside it.
            let path = &self.path;

            self.repeated
                .retain(|(other, _)| other.len() <= path.len() || !other.starts_with(path));

            self.repeated.push((path.clone(), earlier.offset));
        }

        let inside = self.value();

        self.path.pop();
        members.insert(name, Node { offset, inside });
    }

    /// Skip a string, including both quotes.
    fn string(&mut self) {
        self.at += 1;

        while let Some(byte) = self.peek() {
            self.at += 1;

            match byte {
                b'\\' => self.at += 1,
                b'"' => return,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, Position, Positions};

    const TEXT: &str = r#"{
  "color": {
    "ink": { "$value": 1 }
  },
  "é": { "ink": 2 }, "color": { "ink": 3 }
}"#;

    const fn at(line: usize, column: usize) -> Position {
        Position { line, column }
    }

    #[test]
    fn finds_keys_and_items_by_path() {
        let positions = Positions::new(TEXT);

        assert_eq!(positions.find(&["é", "ink"]), Some(at(5, 10)));
        assert_eq!(positions.find(&[] as &[&str]), None);
    }

    #[test]
    fn takes_a_repeated_key_where_it_is_last_written() {
        let positions = Positions::new(TEXT);

        assert_eq!(positions.find(&["color"]), Some(at(5, 22)));
        assert_eq!(positions.find(&["color", "ink"]), Some(at(5, 33)));
    }

    #[test]
    fn falls_back_to_the_nearest_written_member() {
        let positions = Positions::new(r#"{ "a": { "b": 1 } }"#);

        assert_eq!(positions.find(&["a", "c", "d"]), Some(at(1, 3)));
    }

    #[test]
    fn finds_the_ref_of_a_token_without_a_value() {
        let positions = Positions::new(
            "{\n  \"a\": { \"$ref\": \"#/b\" },\n  \"b\": { \"$value\": { \"$ref\": \"#/c\" } }\n}",
        );

        assert_eq!(positions.find(&["a", "$value"]), Some(at(2, 10)));
        assert_eq!(positions.find(&["b", "$value"]), Some(at(3, 10)));
    }

    #[test]
    fn finds_items_in_arrays_and_escaped_keys() {
        let text = "{\n  \"caf\\u00e9\": [10, { \"deep\": true }]\n}";
        let positions = Positions::new(text);

        assert_eq!(positions.find(&["café"]), Some(at(2, 3)));
        assert_eq!(positions.find(&["café", "1"]), Some(at(2, 21)));
        assert_eq!(positions.find(&["café", "1", "deep"]), Some(at(2, 23)));
    }

    #[test]
    fn counts_columns_in_characters() {
        let text = "{ \"é\": 1, \"x\": 2 }";

        // The parser counts the two bytes of é as two columns.
        assert_eq!(Positions::new(text).find(&["x"]), Some(at(1, 11)));
        assert_eq!(Lines::new(text).of_bytes(1, 12), at(1, 11));
    }
}
