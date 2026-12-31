# dtkn

A Rust library that reads design tokens. It supports the format of the W3C
Design Tokens Community Group (DTCG), version 2025.10, with its
[Format][format], [Color][color], and [Resolver][resolver] modules.

Give it a token document, and it gives you typed values with every reference
followed. If the document has mistakes, it tells you what is wrong, on which
line and column.

If you want CSS or other files rather than a Rust API, use the
[`dtkn` command](../dtkn-cli/README.md).

## Read a token document

```rust
let document = dtkn::parse(
    r#"{
        "palette": {
            "$type": "color",
            "black": {
                "$value": { "colorSpace": "srgb", "components": [0, 0, 0] }
            }
        },
        "text": { "$value": "{palette.black}" }
    }"#,
)?;

let text = document.token("text").expect("text is a token");
assert_eq!(text.kind(), dtkn::Type::Color);
assert_eq!(text.reference.as_deref(), Some("palette.black"));
```

`text.value` holds the color itself. `text.reference` holds the token it came
from, in case you want to keep the link in your output.

## Resolve themes

A resolver document combines token files into themes. `Resolver` reads one, and
`resolve` gives you the tokens for the theme you choose. The library doesn't
read files itself, so you pass a function that does:

```rust
use std::fs;
use std::path::Path;

let dir = Path::new("tokens");
let resolver = dtkn::Resolver::parse(&fs::read_to_string(dir.join("tokens.resolver.json"))?)?;

let dark = resolver.resolve(&[("theme", "dark")], |path| {
    fs::read_to_string(dir.join(path))
})?;
```

## What it supports

- **Types:** all 13 token types and all 14 color spaces, with the ranges the
  specification gives for each.
- **References:** `{group.token}` and JSON Pointer `$ref`s, for whole values and
  parts of values. References in a circle are reported.
- **Groups:** inherited types, `$root`, `$extends`, `$description`,
  `$deprecated`, and `$extensions`. Tokens stay in the order you wrote them.
- **Themes:** sets, modifiers, and contexts, from the Resolver module.
- **Lints:** ten optional rules for likely mistakes, such as unused tokens and
  text that is too faint to read. Turn them on with `Options::lints`.
- **Earlier drafts:** `upgrade` converts values such as `"#0066ff"` and
  `"16px"`, which drafts before 2025.10 allowed.
- **Colors:** conversion to sRGB and XYZ, luminance, and contrast ratios.
- **Output:** a parsed document can be written back as DTCG with serde. For CSS,
  Tailwind, JavaScript, TypeScript, and JSON, use
  [`dtkn-export`](../dtkn-export/README.md).

The library passes all 250 cases in the community group's conformance suite,
which is included in `tests/conformance`.

## Errors

An `Error` lists the first problem of every token and group that has one.
Reading has three stages: `$extends`, then names and properties, then types,
references, and values. A mistake in an early stage hides problems in the later
ones until you fix it.

Each `Problem` has a message, the path of the token, and its line and column.

## Performance

Each token is resolved once, no matter how many others refer to it.
[benches/README.md](benches/README.md) describes the benchmarks.

`$extends` and references copy what they name, so a small file can describe a
huge document. The library stops with an error if they copy more than 500,000
values, or 32 MB of text. What is written in the file doesn't count. It can also
stop at a chain of more than 100 references or 200 `$extends`. In a resolver
document, sources can refer to sets at most 1,000 times in one combination. All
of these are far more than a real design system needs.

## Licenses

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or
the [MIT license](LICENSE-MIT), at your option.

The test suite in `tests/conformance/2025.10` is the Design Tokens Community
Group's, under the W3C 3-clause BSD License; see
[its notice](tests/conformance/LICENSE).

[format]: https://www.designtokens.org/tr/2025.10/format/
[color]: https://www.designtokens.org/tr/2025.10/color/
[resolver]: https://www.designtokens.org/tr/2025.10/resolver/
