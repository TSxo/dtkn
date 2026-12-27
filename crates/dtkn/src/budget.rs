//! A limit on what one document can copy.
//!
//! `$extends` copies groups, and references copy values. Copies of copies
//! multiply, so a small file can describe a huge document. For example, if each
//! group holds two groups that extend the one before, every level doubles the
//! size.
//!
//! Only copies count, and not what is written in the document. A large file is
//! never refused for its size.

use serde_json::Value as Json;

/// The most values that a document can copy. Objects, lists, and everything
/// inside them count, so a color in sRGB is 6.
const MAX_VALUES: usize = 500_000;

/// The most text that a document can copy, in bytes. The names of members
/// count.
const MAX_TEXT: usize = 32_000_000;

/// How much more a document can copy.
pub struct Budget {
    /// What has been copied.
    copied: Size,

    /// The most that can be.
    limit: Size,
}

impl Default for Budget {
    fn default() -> Self {
        Self::new(MAX_VALUES, MAX_TEXT)
    }
}

impl Budget {
    /// A budget of this many values and bytes of text.
    pub const fn new(values: usize, text: usize) -> Self {
        Self {
            copied: Size { values: 0, text: 0 },
            limit: Size { values, text },
        }
    }

    /// Count something before it is copied. If it is over the limit, the error
    /// says which limit, such as `more than 500000 values`.
    pub fn copy(&mut self, size: Size) -> Result<(), String> {
        self.copied = self.copied.and(size);

        if self.copied.values > self.limit.values {
            Err(format!("more than {} values", self.limit.values))
        } else if self.copied.text > self.limit.text {
            Err(format!("more than {} bytes of text", self.limit.text))
        } else {
            Ok(())
        }
    }

    /// Whether something was over the limit. Nothing else can be copied then.
    pub const fn is_spent(&self) -> bool {
        self.copied.values > self.limit.values || self.copied.text > self.limit.text
    }
}

/// How large a value is.
#[derive(Clone, Copy)]
pub struct Size {
    /// The number of values, including those inside it.
    values: usize,

    /// The bytes of text in its strings and names.
    text: usize,
}

impl Size {
    /// The size of a value and everything inside it.
    pub fn of(value: &Json) -> Self {
        let own = Self { values: 1, text: 0 };

        match value {
            Json::String(text) => Self { text: text.len(), ..own },
            Json::Array(items) => items.iter().map(Self::of).fold(own, Self::and),
            Json::Object(object) => object
                .iter()
                .map(|(name, value)| Self::of(value).named(name))
                .fold(own, Self::and),
            _ => own,
        }
    }

    /// The size of a group without its members, which are counted on their own.
    pub const fn empty() -> Self {
        Self { values: 1, text: 0 }
    }

    /// Add the name of a member.
    pub const fn named(self, name: &str) -> Self {
        Self { text: self.text.saturating_add(name.len()), ..self }
    }

    /// The size of both.
    const fn and(self, other: Self) -> Self {
        Self {
            values: self.values.saturating_add(other.values),
            text: self.text.saturating_add(other.text),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Budget, Size};

    #[test]
    fn counts_values_and_text_separately() {
        // The object, the list, its two items, and the number.
        let value = json!({ "list": ["ab", "c"], "n": 1 });
        let copy = |values, text| Budget::new(values, text).copy(Size::of(&value));

        assert_eq!(copy(5, 8), Ok(()));
        assert_eq!(copy(4, 8), Err("more than 4 values".to_owned()));
        assert_eq!(copy(5, 7), Err("more than 7 bytes of text".to_owned()));
    }

    #[test]
    fn stays_spent() {
        let mut budget = Budget::new(1, 0);

        assert_eq!(budget.copy(Size::empty()), Ok(()));
        assert!(!budget.is_spent());

        assert!(budget.copy(Size::empty()).is_err());
        assert!(budget.is_spent());
    }
}
