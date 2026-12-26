# Introduction

dtkn turns design tokens into code. You keep your colors, spacing, and type in
JSON files, and dtkn checks them and writes CSS, Tailwind, JavaScript,
TypeScript, or JSON.

Tokens are written in the format of the W3C Design Tokens Community Group
(DTCG), version 2025.10. Here is a small file with a palette color, and a text
color that refers to it:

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

dtkn writes it as CSS:

```css
:root {
  --palette-gray-900: oklch(0.21 0.02 265);

  --color-text: var(--palette-gray-900);
}
```

With dtkn you can:

- find mistakes in your tokens, each with its file, line, and column
- build every output with one command, `dtkn build`
- keep light and dark themes in their own token files, and check them all at
  once
- catch text that is too faint to read, unused tokens, and other likely mistakes
- convert token files written for earlier drafts of the format

## Install

dtkn is installed with Cargo, which comes with [Rust][rust]:

```sh
cargo install dtkn-cli
```

If you use Nix, run `nix profile install` in a checkout of the [repository]
instead.

## Where to go next

- [Getting started](getting-started.md) takes you from an empty directory to a
  built stylesheet.
- [Starting from tokens you have](getting-started.md#starting-from-tokens-you-have)
  sets dtkn up for existing token files.
- [Themes and modifiers](themes.md) adds a dark theme.
- [Configuration](configuration.md) lists every setting in `dtkn.toml`.

To read or write tokens from your own Rust program, use the [`dtkn`][dtkn] and
[`dtkn-export`][dtkn-export] libraries. Their documentation is on docs.rs.

[repository]: https://github.com/TSxo/dtkn
[rust]: https://www.rust-lang.org/tools/install
[dtkn]: https://docs.rs/dtkn
[dtkn-export]: https://docs.rs/dtkn-export
