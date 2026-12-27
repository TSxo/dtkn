# dtkn

> [!NOTE]
> dtkn was build with very heavy use of AI to solve a specific set of problems I
> was having with other tools in my own projects.
>
> It is open source in the hope that others find it useful. I plan to maintain
> it, but please use it at your own discretion.

dtkn turns design tokens into code. You keep your colors, spacing, and type in
JSON files, and dtkn checks them and writes CSS, Tailwind, JavaScript,
TypeScript, or JSON.

It uses the format of the W3C Design Tokens Community Group (DTCG), version
2025.10. This token file has a palette color, and a text color that refers to
it:

```json
{
  "palette": {
    "$type": "color",
    "gray": {
      "900": { "$value": { "colorSpace": "oklch", "components": [0.21, 0.02, 265] } }
    }
  },
  "color": {
    "text": { "$value": "{palette.gray.900}" }
  }
}
```

dtkn writes it as:

```css
:root {
  --palette-gray-900: oklch(0.21 0.02 265);

  --color-text: var(--palette-gray-900);
}
```

- **Clear errors.** Each problem comes with its file, line, and column.
- **Themes.** Keep light and dark themes in their own token files, and check
  every combination at once. Build a stylesheet for each, or one for both with
  `light-dark()`.
- **Lint rules.** Find text that is too faint to read, unused tokens, references
  to deprecated tokens, and more.
- **Older files.** Convert tokens written for drafts before 2025.10.
- **Follows the specification.** dtkn supports the [Format][format],
  [Color][color], and [Resolver][resolver] modules, and passes the community
  group's conformance suite.

## Get started

```sh
cargo install dtkn-cli
dtkn init my-tokens
cd my-tokens
dtkn build
```

This creates a small project and writes `build/tokens.css`. If you already have
a token file, use `dtkn init --source tokens.json` in its directory.

If you use Nix, `nix run` runs dtkn from a checkout of this repository.

## Learn more

- The [guide](https://tsxo.github.io/dtkn/) covers getting started, themes,
  every setting, and every lint rule.
- The [examples](examples/README.md) go from one token file to a design system
  with two themes and two densities.
- The [changelog](CHANGELOG.md) lists what is in each version.

## Crates

| Crate                               | What it is                                                         |
| ----------------------------------- | ------------------------------------------------------------------ |
| [`dtkn-cli`](crates/dtkn-cli)       | the `dtkn` command                                                 |
| [`dtkn`](crates/dtkn)               | a library that reads tokens                                        |
| [`dtkn-export`](crates/dtkn-export) | a library that writes them as CSS, Tailwind, JS, TS, and JSON      |

They support Rust 1.88 and later.

## Development

`nix develop` opens a shell with every tool you need. Then:

```sh
just qc         # run every check, as CI does
just fmt        # format the code and docs
just docs-serve # read the guide at http://localhost:3000
just bench      # run the benchmarks
```

Without Nix, rustup installs the Rust version in `rust-toolchain.toml`. You also
need `just`, `rumdl`, `biome`, `taplo`, and `mdbook`, and a nightly toolchain
for formatting: `cargo +nightly fmt`.

## Licenses

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or
the [MIT license](LICENSE-MIT), at your option. The conformance suite is the
Design Tokens Community Group's, under the W3C 3-clause BSD License; see
[its notice](crates/dtkn/tests/conformance/LICENSE).

[format]: https://www.designtokens.org/tr/2025.10/format/
[color]: https://www.designtokens.org/tr/2025.10/color/
[resolver]: https://www.designtokens.org/tr/2025.10/resolver/
