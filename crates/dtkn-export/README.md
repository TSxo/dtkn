# dtkn-export

A Rust library that writes design tokens as CSS, Tailwind, JavaScript,
TypeScript, and JSON. Read your tokens with [`dtkn`](../dtkn/README.md), then
pass the result to one of these modules:

| Module     | Writes                                                               |
| ---------- | -------------------------------------------------------------------- |
| `css`      | CSS custom properties, with references kept as `var()`               |
| `tailwind` | a Tailwind CSS v4 theme                                              |
| `js`       | a JavaScript or TypeScript module                                    |
| `json`     | a flat JSON object, or a DTCG document with every reference replaced |

```rust
use dtkn_export::css;

let tokens = dtkn::parse(r#"{
    "space": {
        "$type": "dimension",
        "small": { "$value": { "value": 4, "unit": "px" } },
        "gap": { "$value": "{space.small}" }
    }
}"#)?;

let stylesheet = css::stylesheet(&tokens, &css::Options::default())?;
// :root {
//   --space-small: 4px;
//   --space-gap: var(--space-small);
// }
```

To write a light and a dark theme together, use `css::light_dark` or
`tailwind::light_dark`. Colors that differ are written with CSS's `light-dark()`
function, and nothing else may differ:

```rust
use dtkn_export::css;

let light = dtkn::parse(r#"{
    "paper": { "$type": "color", "$value": { "colorSpace": "oklch", "components": [0.98, 0, 0] } }
}"#)?;
let dark = dtkn::parse(r#"{
    "paper": { "$type": "color", "$value": { "colorSpace": "oklch", "components": [0.2, 0, 0] } }
}"#)?;

let stylesheet = css::light_dark(&light, &dark, &css::Options::default())?;
// :root {
//   --paper: light-dark(oklch(0.98 0 0), oklch(0.2 0 0));
// }
```

Each function returns a string and doesn't write any files.

CSS and Tailwind output can fail. For example, two tokens may end up with the
same property name, or a color may be put in Tailwind's `spacing` namespace. The
`Error` names the tokens at fault.

The guide shows
[what each format looks like](https://tsxo.github.io/dtkn/formats.html). To
write files without any Rust, use the [`dtkn` command](../dtkn-cli/README.md).

## Licenses

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or
the [MIT license](LICENSE-MIT), at your option.
