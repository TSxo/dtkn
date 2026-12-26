//! Hex colors, such as `#0066ff`.

/// The red, green, and blue of a hex color, and its alpha if it has one.
/// Accepts `#rgb`, `#rgba`, `#rrggbb`, and `#rrggbbaa`.
pub fn rgba(text: &str) -> Option<([u8; 3], Option<u8>)> {
    let digits: Vec<u8> = text
        .strip_prefix('#')?
        .chars()
        .map(|digit| {
            digit
                .to_digit(16)
                .and_then(|digit| u8::try_from(digit).ok())
        })
        .collect::<Option<_>>()?;

    let bytes: Vec<u8> = match digits.len() {
        // In the short form, one digit stands for two: `f` means `ff`.
        3 | 4 => digits.iter().map(|digit| digit * 0x11).collect(),
        6 | 8 => digits
            .as_chunks()
            .0
            .iter()
            .map(|[high, low]| high * 0x10 + low)
            .collect(),
        _ => return None,
    };

    match *bytes.as_slice() {
        [red, green, blue] => Some(([red, green, blue], None)),
        [red, green, blue, alpha] => Some(([red, green, blue], Some(alpha))),
        _ => None,
    }
}

/// The red, green, and blue of `#rrggbb`, the only form that the Color module
/// allows for `hex`.
pub fn rgb(text: &str) -> Option<[u8; 3]> {
    if text.len() == "#rrggbb".len() {
        rgba(text).map(|(rgb, _)| rgb)
    } else {
        None
    }
}

/// Write red, green, and blue as `#rrggbb`.
pub fn write([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_length_doubling_single_digits() {
        assert_eq!(rgba("#06f"), Some(([0x00, 0x66, 0xff], None)));
        assert_eq!(rgba("#06F8"), Some(([0x00, 0x66, 0xff], Some(0x88))));
        assert_eq!(rgba("#0066ff"), Some(([0x00, 0x66, 0xff], None)));
        assert_eq!(rgba("#1a2B3c4d"), Some(([0x1a, 0x2b, 0x3c], Some(0x4d))));
    }

    #[test]
    fn rejects_other_forms() {
        for text in [
            "",
            "#",
            "0066ff",
            "#0066f",
            "#+f0000",
            "#00gg00",
            "#é0000",
            "#0066ff000",
        ] {
            assert_eq!(rgba(text), None, "{text}");
        }
    }

    #[test]
    fn reads_a_fallback_only_with_six_digits() {
        assert_eq!(rgb("#0066ff"), Some([0x00, 0x66, 0xff]));

        for text in ["#06f", "#06f8", "#0066ff80", "0066ff0", "#é0000"] {
            assert_eq!(rgb(text), None, "{text}");
        }
    }

    #[test]
    fn writes_six_lowercase_digits() {
        assert_eq!(write([0x00, 0x0a, 0xff]), "#000aff");
    }
}
