# dtkn-cli

The `dtkn` command turns design tokens into code. It checks token files in the
[DTCG 2025.10 format][format], and writes CSS, Tailwind, JavaScript, TypeScript,
and JSON.

## Install

```sh
cargo install dtkn-cli
```

If you use Nix, run `nix profile install` in a checkout of the [repository]
instead.

## Get started

```console
$ dtkn init my-tokens
wrote my-tokens/dtkn.toml
wrote my-tokens/tokens.json
run `dtkn build` in my-tokens to write the outputs in dtkn.toml
$ cd my-tokens
$ dtkn build
wrote build/tokens.css
```

`tokens.json` holds the tokens. `dtkn.toml` says which files to write and what
to check. If you already have a token file, use
`dtkn init --source tokens.json`.

When something is wrong, dtkn shows you where, and `dtkn build` writes nothing:

```console
$ dtkn check
tokens.json:10:15: color.text: refers to palette.grey.900, which is not a token
1 of 1 documents have problems
```

## Commands

| Command            | What it does                                            |
| ------------------ | ------------------------------------------------------- |
| `dtkn init`        | creates a project, or a `dtkn.toml` for tokens you have |
| `dtkn check`       | finds problems                                          |
| `dtkn build`       | writes every output in `dtkn.toml`                      |
| `dtkn list`        | shows every token and its value                         |
| `dtkn export`      | writes one format, without a `dtkn.toml`                |
| `dtkn resolve`     | prints the tokens as DTCG, with references replaced     |
| `dtkn migrate`     | converts a file written for an earlier draft            |
| `dtkn completions` | sets up tab completion in your shell                    |

## Guide

The [guide](https://tsxo.github.io/dtkn/) covers everything in detail:

- [Getting started](https://tsxo.github.io/dtkn/getting-started.html)
- [Themes and modifiers](https://tsxo.github.io/dtkn/themes.html)
- [Configuration](https://tsxo.github.io/dtkn/configuration.html): every setting
  in `dtkn.toml`
- [Lint rules](https://tsxo.github.io/dtkn/lints.html)
- [Output formats](https://tsxo.github.io/dtkn/formats.html)
- [Commands](https://tsxo.github.io/dtkn/commands.html): every option, and exit
  codes
- [Earlier drafts](https://tsxo.github.io/dtkn/earlier-drafts.html)
- [Reading the specification](https://tsxo.github.io/dtkn/specification.html)

To read or write tokens from Rust, use the [`dtkn`](../dtkn/README.md) and
[`dtkn-export`](../dtkn-export/README.md) libraries.

[repository]: https://github.com/TSxo/dtkn
[format]: https://www.designtokens.org/tr/2025.10/format/
