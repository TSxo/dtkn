//! Tests with random documents.

use dtkn::value::ColorSpace;
use dtkn::{Options, Type, Value};
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree as _;
use proptest::test_runner::TestRunner;
use serde_json::{Value as Json, json};

/// Keys for the random documents: those that dtkn knows, and a few that it does
/// not.
const KEYS: &[&str] = &[
    "$type",
    "$value",
    "$ref",
    "$extends",
    "$root",
    "$deprecated",
    "a",
    "b",
    "colorSpace",
    "components",
    "value",
    "unit",
];

/// Strings that are type names, references, units, or color spaces.
const STRINGS: &[&str] = &[
    "color",
    "number",
    "dimension",
    "shadow",
    "{a}",
    "{a.b}",
    "{b}",
    "#",
    "#/a",
    "#/a/$value",
    "#/b/$value/components/0",
    "px",
    "srgb",
    "none",
];

/// A random JSON document, a few levels deep, made from the keys and strings
/// above.
fn document() -> impl Strategy<Value = Json> {
    let leaf = prop_oneof![
        Just(Json::Null),
        any::<bool>().prop_map(Json::Bool),
        (-2.0..400.0_f64).prop_map(Json::from),
        prop::sample::select(STRINGS).prop_map(Json::from),
    ];

    leaf.prop_recursive(4, 64, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Json::Array),
            prop::collection::vec((prop::sample::select(KEYS), inner), 0..6).prop_map(|members| {
                Json::Object(
                    members
                        .into_iter()
                        .map(|(key, value)| (key.to_owned(), value))
                        .collect(),
                )
            }),
        ]
    })
}

/// A random value of a type. It is usually valid, but any [`part`] of it can be
/// a reference or something else.
fn value(kind: Type) -> BoxedStrategy<Json> {
    let number = || (0.0..100.0_f64).prop_map(Json::from);

    let measure = |units: &'static [&'static str]| {
        (number(), select(units)).prop_map(|(value, unit)| json!({ "value": value, "unit": unit }))
    };

    let fraction = || 0.0..1.0_f64;

    match kind {
        Type::Number => number().boxed(),
        Type::Color => (select(ColorSpace::ALL), [fraction(), fraction(), fraction()], fraction())
            .prop_map(|(space, components, alpha)| {
                json!({ "colorSpace": space.name(), "components": components, "alpha": alpha })
            })
            .boxed(),
        Type::Dimension => measure(&["px", "rem"]).boxed(),
        Type::Duration => measure(&["ms", "s"]).boxed(),
        Type::FontFamily => select(&["Inter", "serif"][..]).prop_map(Json::from).boxed(),
        Type::FontWeight => (1..1000).prop_map(Json::from).boxed(),
        Type::CubicBezier => [fraction(), fraction(), fraction(), fraction()]
            .prop_map(|points| json!(points))
            .boxed(),
        Type::StrokeStyle => prop_oneof![
            Just(json!("dashed")),
            part(Type::Dimension)
                .prop_map(|length| json!({ "dashArray": [length], "lineCap": "round" })),
        ]
        .boxed(),
        Type::Border => (part(Type::Color), part(Type::Dimension), part(Type::StrokeStyle))
            .prop_map(|(color, width, style)| {
                json!({ "color": color, "width": width, "style": style })
            })
            .boxed(),
        Type::Transition => (part(Type::Duration), part(Type::Duration), part(Type::CubicBezier))
            .prop_map(|(duration, delay, curve)| {
                json!({ "duration": duration, "delay": delay, "timingFunction": curve })
            })
            .boxed(),
        Type::Shadow => (part(Type::Color), part(Type::Dimension), part(Type::Dimension))
            .prop_map(|(color, offset, blur)| {
                json!([{
                    "color": color, "offsetX": offset, "offsetY": offset, "blur": blur,
                    "spread": blur,
                }])
            })
            .boxed(),
        Type::Gradient => prop::collection::vec((part(Type::Color), part(Type::Number)), 1..3)
            .prop_map(|stops| {
                stops
                    .into_iter()
                    .map(|(color, position)| json!({ "color": color, "position": position }))
                    .collect()
            })
            .boxed(),
        Type::Typography => (
            part(Type::FontFamily),
            part(Type::Dimension),
            part(Type::FontWeight),
            part(Type::Number),
        )
            .prop_map(|(family, size, weight, height)| {
                json!({
                    "fontFamily": family, "fontSize": size, "fontWeight": weight,
                    "letterSpacing": size, "lineHeight": height,
                })
            })
            .boxed(),
        other => panic!("add values for {other}"),
    }
}

/// A random value of a type, a reference, or anything else.
fn part(kind: Type) -> impl Strategy<Value = Json> {
    prop_oneof![
        16 => value(kind),
        2 => select(&["{a}", "{group.b}"][..]).prop_map(Json::from),
        1 => document(),
    ]
}

/// A random document with tokens of any type, one of them in a group that
/// another extends.
fn tokens() -> impl Strategy<Value = Json> {
    let token = || {
        select(Type::ALL).prop_flat_map(|kind| {
            part(kind).prop_map(move |value| json!({ "$type": kind.name(), "$value": value }))
        })
    };

    (token(), token(), token()).prop_map(|(a, b, c)| {
        json!({ "a": a, "group": { "b": b }, "copy": { "$extends": "{group}", "c": c } })
    })
}

/// If few of the random documents were valid, the tests below would check
/// little.
#[test]
fn many_random_documents_are_valid() {
    let mut runner = TestRunner::deterministic();

    let valid = (0..200)
        .filter(|_| {
            let document = tokens().new_tree(&mut runner).expect("makes a document");

            dtkn::parse(&document.current().to_string()).is_ok()
        })
        .count();

    assert!((50..150).contains(&valid), "{valid} of 200 are valid");
}

/// A random token name. It can have any characters that the specification
/// allows, including the `/` and `~` that JSON Pointers escape.
fn name() -> impl Strategy<Value = String> {
    "[a-z/~ -][a-z0-9/~ $-]{0,7}"
}

proptest! {
    #[test]
    fn parsing_never_panics(document in prop_oneof![document(), tokens()]) {
        let text = document.to_string();

        let _ = dtkn::parse(&text);
        let _ = dtkn::Resolver::parse(&text);
        let _ = dtkn::parse_with(&text, &Options::default().upgrade(true).lint(true));
    }

    /// Unlike the documents above, most of these are not valid JSON.
    #[test]
    fn reading_part_of_a_text_never_panics(document in tokens(), end in 0..400_usize) {
        let text: String = document.to_string().chars().take(end).collect();

        let _ = dtkn::parse(&text);
        let _ = dtkn::Resolver::parse(&text);
    }

    #[test]
    fn references_have_the_value_they_refer_to(name in name(), number in -1e9..1e9_f64) {
        let pointer = format!("#/{}", name.replace('~', "~0").replace('/', "~1"));

        let document = json!({
            "base": { name.clone(): { "$type": "number", "$value": number } },
            "curly": { "$value": format!("{{base.{name}}}") },
            "pointer": { "$ref": format!("#/base{}/$value", &pointer[1..]) },
        });

        let parsed = dtkn::parse(&document.to_string()).map_err(|error| {
            TestCaseError::fail(error.to_string())
        })?;

        let value = |path| parsed.token(path).map(|token| &token.value);
        let expected = Value::Number(number);

        prop_assert_eq!(value("curly"), Some(&expected));
        prop_assert_eq!(value("pointer"), Some(&expected));
    }
}
