//! Write the value of a token.

use std::fmt::Write as _;

use dtkn::value::{
    Color, ColorSpace, Component, Dimension, Duration, FontFamily, GradientStop, ShadowLayer,
    StrokeName, StrokeStyle, Typography,
};
use dtkn::{Token, Value};

use super::expression::Expression;

/// A part of a type style.
#[derive(Clone, Copy)]
pub enum Part {
    /// `fontFamily`.
    FontFamily,

    /// `fontSize`.
    FontSize,

    /// `fontWeight`.
    FontWeight,

    /// `letterSpacing`.
    LetterSpacing,

    /// `lineHeight`.
    LineHeight,
}

/// How to write a value. Some of Tailwind's namespaces can't use the usual
/// form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// As CSS properties take it, with references as `var()`.
    Usual,

    /// Without `var()`, which media queries and container queries can't read.
    /// Every reference is written as its value.
    Resolved,

    /// For shadows in `drop-shadow()` and `text-shadow`, which take no spread.
    /// A reference to a shadow in the usual form is written as its value.
    WithoutSpread,
}

/// Writes the value of one token, with its references as `var()`.
pub(super) struct Writer<'a> {
    /// The token.
    pub token: &'a Token,

    /// The form to write it in.
    pub form: Form,

    /// Gives the property name for the path of a token, or `None` if it is not
    /// in this output. A reference to that token is then written as its value.
    pub names: &'a dyn Fn(&str) -> Option<String>,

    /// Gives the form that the token at a path is written in.
    pub forms: &'a dyn Fn(&str) -> Form,
}

impl Writer<'_> {
    /// The whole value. Type styles are written with [`Self::typography`]
    /// instead, because CSS has no value that can hold all of one.
    pub(super) fn value(&self) -> Expression {
        let value = match &self.token.value {
            Value::Color(value) => color(value),
            Value::Dimension(value) => dimension(value),
            Value::FontFamily(value) => font_family(value),
            Value::FontWeight(value) => number(value.value()),
            Value::Duration(value) => duration(value),
            Value::CubicBezier(curve) => cubic_bezier(curve.0),
            Value::Number(value) => number(*value),
            Value::StrokeStyle(value) => stroke_style(value),
            Value::Border(border) => Expression::spaced(vec![
                self.part("/width", dimension(&border.width)),
                self.part("/style", stroke_style(&border.style)),
                self.part("/color", color(&border.color)),
            ]),
            Value::Transition(transition) => Expression::spaced(vec![
                self.part("/duration", duration(&transition.duration)),
                self.part(
                    "/timingFunction",
                    cubic_bezier(transition.timing_function.0),
                ),
                self.part("/delay", duration(&transition.delay)),
            ]),
            Value::Shadow(shadow) => self.items(&shadow.0, Self::layer),
            Value::Gradient(gradient) => self.items(&gradient.0, Self::stop),
            // A type that was added to the specification after this was
            // written.
            _ => text("initial"),
        };

        self.whole("", value)
    }

    /// One part of a type style. `suffix` is the end of its property name.
    pub(super) fn typography(&self, style: &Typography, part: Part, suffix: &str) -> Expression {
        let value = match part {
            Part::FontFamily => self.part("/fontFamily", font_family(&style.font_family)),
            Part::FontSize => self.part("/fontSize", dimension(&style.font_size)),
            Part::FontWeight => self.part("/fontWeight", number(style.font_weight.value())),
            Part::LetterSpacing => self.part("/letterSpacing", dimension(&style.letter_spacing)),
            Part::LineHeight => self.part("/lineHeight", number(style.line_height)),
        };

        self.whole(suffix, value)
    }

    /// Each item of a list, such as the layers of a shadow. An item can be a
    /// reference itself, to a token of the same type.
    fn items<T>(&self, items: &[T], write: impl Fn(&Self, usize, &T) -> Expression) -> Expression {
        let items = items
            .iter()
            .enumerate()
            .map(|(position, item)| {
                let value = write(self, position, item);
                let target = self.target(&format!("/{position}"));

                match target.and_then(|target| self.name_in_form(target)) {
                    Some(name) => reference(format!("var({name})"), value),
                    None => value,
                }
            })
            .collect();

        Expression::listed(items)
    }

    /// The layer of a shadow at `position`.
    fn layer(&self, position: usize, layer: &ShadowLayer) -> Expression {
        let inset = layer.inset.then(|| text("inset"));

        let spread = (self.form != Form::WithoutSpread)
            .then(|| self.field(position, "spread", dimension(&layer.spread)));

        let lengths = [
            self.field(position, "offsetX", dimension(&layer.offset_x)),
            self.field(position, "offsetY", dimension(&layer.offset_y)),
            self.field(position, "blur", dimension(&layer.blur)),
        ];

        let color = self.field(position, "color", color(&layer.color));

        Expression::spaced(
            inset
                .into_iter()
                .chain(lengths)
                .chain(spread)
                .chain([color])
                .collect(),
        )
    }

    /// The stop of a gradient at `position`.
    fn stop(&self, position: usize, stop: &GradientStop) -> Expression {
        // CSS takes the position of a stop as a percentage. `var()` would give
        // the number as it is written, so it is used only if that is in range.
        let at = text(percent(stop.clamped_position()));

        let name = self
            .name_at(&format!("/{position}/position"))
            .filter(|_| (0.0..=1.0).contains(&stop.position));

        let at = match name {
            Some(name) => reference(format!("calc(var({name}) * 100%)"), at),
            None => at,
        };

        Expression::spaced(vec![self.field(position, "color", color(&stop.color)), at])
    }

    /// `value`, or a reference if the whole value of the token is one. `suffix`
    /// is the end of the property name, for a part of a type style.
    fn whole(&self, suffix: &str, value: Expression) -> Expression {
        let target = self.token.reference.as_deref();

        match target.and_then(|target| self.name_in_form(target)) {
            Some(name) => reference(format!("var({name}{suffix})"), value),
            None => value,
        }
    }

    /// `value`, or a reference if the part of the token at `at` is one.
    fn part(&self, at: &str, value: Expression) -> Expression {
        match self.name_at(at) {
            Some(name) => reference(format!("var({name})"), value),
            None => value,
        }
    }

    /// `value`, or a reference if that field of the item at `position` is one.
    /// If the token has one shadow and not a list, the field is at `/color`,
    /// not `/0/color`.
    fn field(&self, position: usize, field: &str, value: Expression) -> Expression {
        let at = format!("/{position}/{field}");

        if position == 0 && self.name_at(&at).is_none() {
            self.part(&format!("/{field}"), value)
        } else {
            self.part(&at, value)
        }
    }

    /// The property that the part at `at`, such as `/color`, refers to. `None`
    /// if the part is not a reference, or if that token is not in this output.
    fn name_at(&self, at: &str) -> Option<String> {
        self.target(at).and_then(|target| self.name(target))
    }

    /// The path of the token that the part at `at` refers to.
    fn target(&self, at: &str) -> Option<&str> {
        let part = self.token.parts.iter().find(|part| part.at == at)?;

        Some(&part.token)
    }

    /// The property for the token at `path`, if this value can refer to it.
    fn name(&self, path: &str) -> Option<String> {
        if self.form == Form::Resolved {
            return None;
        }

        (self.names)(path)
    }

    /// The property for the token at `path`, which has the same type as this
    /// one. `None` if it is written in a form that can't be used here.
    fn name_in_form(&self, path: &str) -> Option<String> {
        if self.form == Form::WithoutSpread && (self.forms)(path) != self.form {
            return None;
        }

        self.name(path)
    }
}

/// A value without colors or references.
fn text(css: impl Into<String>) -> Expression {
    Expression::Text(css.into())
}

/// A reference, written as `css`, and the value it leads to.
fn reference(css: String, value: Expression) -> Expression {
    Expression::Reference { css, value: Box::new(value) }
}

/// Write a color in its own color space, such as `oklch(0.7 0.1 250 / 0.5)`.
fn color(color: &Color) -> Expression {
    let (function, units) = match color.space {
        ColorSpace::Hsl => (String::from("hsl("), ["", "%", "%"]),
        ColorSpace::Hwb => (String::from("hwb("), ["", "%", "%"]),
        ColorSpace::Lab => (String::from("lab("), [""; 3]),
        ColorSpace::Lch => (String::from("lch("), [""; 3]),
        ColorSpace::Oklab => (String::from("oklab("), [""; 3]),
        ColorSpace::Oklch => (String::from("oklch("), [""; 3]),
        // CSS has the other color spaces under the same names.
        space => (format!("color({} ", space.name()), [""; 3]),
    };

    let components: Vec<String> = color
        .components
        .iter()
        .zip(units)
        .map(|(value, unit)| component(*value, unit))
        .collect();

    let mut css = function + &components.join(" ");

    if color.alpha < 1.0 {
        let _ = write!(css, " / {}", decimal(color.alpha));
    }

    css.push(')');

    Expression::Color(css)
}

/// Write one component of a color, or `none` if it is missing.
fn component(component: Component, unit: &str) -> String {
    match component {
        Component::Number(value) => format!("{}{unit}", decimal(value)),
        Component::Missing => String::from("none"),
    }
}

/// Write a dimension, such as `16px`.
fn dimension(dimension: &Dimension) -> Expression {
    text(decimal(dimension.value) + dimension.unit.name())
}

/// Write a duration, such as `200ms`.
fn duration(duration: &Duration) -> Expression {
    text(decimal(duration.value) + duration.unit.name())
}

/// Write an easing curve, such as `cubic-bezier(0.4, 0, 0.2, 1)`.
fn cubic_bezier(curve: [f64; 4]) -> Expression {
    text(format!("cubic-bezier({})", curve.map(decimal).join(", ")))
}

/// Write font names. All are quoted except CSS's own, such as `serif`.
fn font_family(family: &FontFamily) -> Expression {
    const GENERIC: [&str; 13] = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "ui-serif",
        "ui-sans-serif",
        "ui-monospace",
        "ui-rounded",
        "math",
        "emoji",
        "fangsong",
    ];

    let written = |name: &String| {
        if GENERIC.contains(&name.as_str()) {
            name.clone()
        } else {
            quoted(name)
        }
    };

    let names: Vec<String> = family.0.iter().map(written).collect();

    text(names.join(", "))
}

/// Write text as a CSS string, in double quotes.
fn quoted(text: &str) -> String {
    let mut css = String::from("\"");

    for character in text.chars() {
        match character {
            '"' | '\\' => css.extend(['\\', character]),
            _ if character.is_control() => css.push_str(&escape_control(character)),
            _ => css.push(character),
        }
    }

    css.push('"');

    css
}

/// Write a control character, such as a line break, as its code. CSS doesn't
/// allow a line break in a string or a name. The space ends the code.
pub(super) fn escape_control(character: char) -> String {
    format!("\\{:x} ", u32::from(character))
}

/// The CSS keyword for a line style. CSS cannot draw an exact dash pattern, so
/// one becomes `dashed`.
fn stroke_style(style: &StrokeStyle) -> Expression {
    text(match style {
        StrokeStyle::Named(name) => match name {
            StrokeName::Solid => "solid",
            StrokeName::Dashed => "dashed",
            StrokeName::Dotted => "dotted",
            StrokeName::Double => "double",
            StrokeName::Groove => "groove",
            StrokeName::Ridge => "ridge",
            StrokeName::Outset => "outset",
            StrokeName::Inset => "inset",
        },
        StrokeStyle::Pattern(_) => "dashed",
    })
}

/// Write a number, such as `1.5`.
fn number(value: f64) -> Expression {
    text(decimal(value))
}

/// Write a number as text: exact, as short as possible, without an exponent,
/// and never `-0`.
fn decimal(value: f64) -> String {
    if value == 0.0 {
        String::from("0")
    } else {
        value.to_string()
    }
}

/// Write a fraction as a percentage. For example, `0.3` becomes `30%`. The
/// result is rounded to a millionth of a percent, because `0.3 * 100.0` is
/// `30.000000000000004` in binary.
fn percent(fraction: f64) -> String {
    let scaled = (fraction * 100.0 * 1e6).round() / 1e6;

    decimal(scaled) + "%"
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use crate::css::{Options, stylesheet};
    use crate::test_support::{color, declarations, parse, px};

    /// The declarations for a document, with the default options.
    fn css(document: &Json) -> Vec<String> {
        let css = stylesheet(&parse(document), &Options::default());

        declarations(&css.expect("the tokens can be written"))
    }

    #[test]
    fn escapes_what_a_string_cannot_hold() {
        let document = json!({
            "font": { "$type": "fontFamily", "$value": ["a\nb", "c\"d\\e", "serif"] },
        });

        assert_eq!(css(&document), [r#"--font: "a\a b", "c\"d\\e", serif;"#]);
    }

    #[test]
    fn writes_colors_in_their_own_space() {
        let document = json!({
            "a": color("oklch", &json!([0.7, 0.1, 250])),
            "b": color("hsl", &json!(["none", 50, 40])),
            "c": color("display-p3", &json!([1, 0, 0])),
            "d": {
                "$type": "color",
                "$value": { "colorSpace": "srgb", "components": [0, 0, 0], "alpha": 0.25 },
            },
        });

        assert_eq!(
            css(&document),
            [
                "--a: oklch(0.7 0.1 250);",
                "--b: hsl(none 50% 40%);",
                "--c: color(display-p3 1 0 0);",
                "--d: color(srgb 0 0 0 / 0.25);",
            ]
        );
    }

    #[test]
    fn keeps_aliases_as_variables() {
        let document = json!({
            "size": { "$type": "dimension", "$value": px(16.0) },
            "body": { "$value": "{size}" },
            "type": {
                "$type": "typography",
                "base": {
                    "$value": {
                        "fontFamily": ["Inter", "sans-serif"],
                        "fontSize": "{size}",
                        "fontWeight": 400,
                        "letterSpacing": px(0.0),
                        "lineHeight": 1.5,
                    },
                },
                "lead": { "$value": "{type.base}" },
            },
        });

        assert_eq!(
            css(&document),
            [
                "--size: 16px;",
                "--body: var(--size);",
                "--type-base-font-family: \"Inter\", sans-serif;",
                "--type-base-font-size: var(--size);",
                "--type-base-font-weight: 400;",
                "--type-base-letter-spacing: 0px;",
                "--type-base-line-height: 1.5;",
                "--type-lead-font-family: var(--type-base-font-family);",
                "--type-lead-font-size: var(--type-base-font-size);",
                "--type-lead-font-weight: var(--type-base-font-weight);",
                "--type-lead-letter-spacing: var(--type-base-letter-spacing);",
                "--type-lead-line-height: var(--type-base-line-height);",
            ]
        );
    }

    #[test]
    fn writes_composite_values() {
        let ms = |value: f64| json!({ "value": value, "unit": "ms" });
        let black = json!({ "colorSpace": "srgb", "components": [0, 0, 0] });

        let document = json!({
            "rule": {
                "$type": "border",
                "$value": { "color": black, "width": px(1.0), "style": "dashed" },
            },
            "lift": {
                "$type": "shadow",
                "$value": [
                    { "color": black, "offsetX": px(0.0), "offsetY": px(1.0), "blur": px(2.0), "spread": px(0.0) },
                    { "color": black, "offsetX": px(0.0), "offsetY": px(0.0), "blur": px(1.0), "spread": px(0.0), "inset": true },
                ],
            },
            "fade": {
                "$type": "gradient",
                "$value": [{ "color": black, "position": 0.3 }, { "color": black, "position": 1 }],
            },
            "enter": {
                "$type": "transition",
                "$value": { "duration": ms(200.0), "delay": ms(0.0), "timingFunction": [0.2, 0, 0, 1] },
            },
        });

        assert_eq!(
            css(&document),
            [
                "--rule: 1px dashed color(srgb 0 0 0);",
                "--lift: 0px 1px 2px 0px color(srgb 0 0 0), inset 0px 0px 1px 0px color(srgb 0 0 0);",
                "--fade: color(srgb 0 0 0) 30%, color(srgb 0 0 0) 100%;",
                "--enter: 200ms cubic-bezier(0.2, 0, 0, 1) 0ms;",
            ]
        );
    }

    #[test]
    fn keeps_aliases_inside_composite_values() {
        let black = json!({ "colorSpace": "srgb", "components": [0, 0, 0] });

        let document = json!({
            "ink": { "$type": "color", "$value": black },
            "hair": { "$type": "dimension", "$value": px(1.0) },
            "half": { "$type": "number", "$value": 0.5 },
            "rule": {
                "$type": "border",
                "$value": { "color": "{ink}", "width": { "$ref": "#/hair/$value" }, "style": "solid" },
            },
            "base": {
                "$type": "shadow",
                "$value": { "color": "{ink}", "offsetX": px(0.0), "offsetY": "{hair}", "blur": px(2.0), "spread": px(0.0) },
            },
            "lift": {
                "$type": "shadow",
                "$value": [
                    "{base}",
                    { "color": black, "offsetX": px(0.0), "offsetY": px(0.0), "blur": "{hair}", "spread": px(0.0) },
                ],
            },
            "fade": {
                "$type": "gradient",
                "$value": [{ "color": "{ink}", "position": "{half}" }, { "color": black, "position": 1 }],
            },
        });

        assert_eq!(
            css(&document)[3..],
            [
                "--rule: var(--hair) solid var(--ink);",
                "--base: 0px var(--hair) 2px 0px var(--ink);",
                "--lift: var(--base), 0px 0px var(--hair) 0px color(srgb 0 0 0);",
                "--fade: var(--ink) calc(var(--half) * 100%), color(srgb 0 0 0) 100%;",
            ]
        );
    }

    /// `var()` would give the number as written, which is past the end.
    #[test]
    fn limits_a_gradient_position_that_is_a_reference() {
        let stop = |position: &str| json!({ "color": "{ink}", "position": position });

        assert_eq!(
            css(&json!({
                "ink": color("srgb", &json!([0, 0, 0])),
                "at": { "$type": "number", "half": { "$value": 0.5 }, "over": { "$value": 1.5 } },
                "fade": { "$type": "gradient", "$value": [stop("{at.half}"), stop("{at.over}")] },
            }))
            .last()
            .map(String::as_str),
            Some("--fade: var(--ink) calc(var(--at-half) * 100%), var(--ink) 100%;")
        );
    }
}
