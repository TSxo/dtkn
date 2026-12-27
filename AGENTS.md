# Working on dtkn

## Purpose

dtkn reads design tokens in the Design Tokens Community Group format, 2025.10:
the Format, Color, and Resolver modules. It checks documents with precise
positions, resolves references and resolver contexts into typed values, and
writes them for other tools. The specification is the authority. Where it is
silent, as on how outputs are written, follow what established tools do
(Terrazzo, Style Dictionary, and Tokens Studio) unless there is a concrete
reason to differ, and say so in the docs when dtkn does differ.

## Repository map

| Location                        | Responsibility                                                                                                                                                                                        |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/dtkn`                   | The library: parsing, references, `$extends`, resolver documents, positions, earlier-draft upgrades, and lints. Spec only; no opinions about output.                                                  |
| `crates/dtkn-export`            | Writes a resolved `Group` as CSS, Tailwind v4, JS and TS, JSON, or resolved DTCG. Returns text; touches no files.                                                                                     |
| `crates/dtkn-cli`               | The `dtkn` command: `init`, `check`, `build` from `dtkn.toml`, `list`, `resolve`, `export`, `migrate`, and `completions`. Reads files, picks tokens with `include` and `exclude`, and writes outputs. |
| `crates/dtkn/tests/conformance` | The community group's conformance suite, kept exactly as published, with its own license.                                                                                                             |
| `examples`                      | Five projects, each with a `dtkn.toml` and the outputs `dtkn build` writes, kept current by a test. `basic` and `themes` are exactly what `dtkn init` writes.                                         |
| `docs`                          | The guide, built with mdBook and published to GitHub Pages.                                                                                                                                           |

The binary is `dtkn` and its configuration is `dtkn.toml`.

## Design principles

- Report every problem found in the stage that fails, each with its path, file,
  line, and column, pointed at the part at fault. Notes and warnings have the
  same shape and carry a code.
- Keep the strict reading the default. Upgrading earlier drafts and linting are
  opt-in through `Options`, and the document still reads with warnings.
- Lints are named in kebab-case, such as `deprecated-reference` and
  `duplicate-key`, and the name is the code users see and configure.
- Keep aliases as aliases in outputs that can express them, as `var(--…)` in
  CSS, and write resolved values where they cannot.
- Public structs that may grow are `#[non_exhaustive]` and come with `Default`
  and chainable setters. The API is pre-1.0, but prefer additive changes.

## Working agreements

- Do not commit, push, publish, or add dependencies without explicit
  authorization. The user stages files themselves: do not run `git add`,
  `git mv`, or anything else that changes the index. Scratch copies are fine.
- Discuss public API changes, new dependencies, and new formats or commands
  before implementing them. Do not silently broaden a task.
- Prefer moving files aside over deleting them when unsure.
- When reviewing, prioritize correctness and regressions, reproduce with real
  documents and the built binary where possible, and give file references.

## Code, tests, and documentation

- Rust 2024 with the workspace lints: unsafe code denied, Clippy pedantic and
  nursery denied, broken rustdoc links denied, and `mod_module_files` denied, so
  use `foo.rs` and `foo/` rather than `mod.rs`. Prefer a focused
  `#[expect(…, reason = "…")]` over a broad allowance.
- Keep unit tests in the file they test, or in `tests.rs` beside it if they make
  the file hard to read, as in `config/tests.rs`. The tests of the command are
  in `crates/dtkn-cli/tests/cli`, one file for each command. Integration tests
  are for the public API, the CLI, the conformance suite, and property tests.
- Leave a blank line between documented struct fields and enum variants.
- In function bodies, leave a blank line before and after a statement that spans
  several lines, and before the value a function returns. Keep short one-line
  statements together. `rustfmt` doesn't check this.
- Write documentation in American English with the Oxford comma. Describe
  current behavior, not its history ("now adds" and similar).
- Hide imports in rustdoc examples with `#`. Keep README examples compiling or
  matching real output.
- Conformance expectations in `expected.txt` match messages by substring: keep
  serde's wording when adding to a message, and never edit the suite.
- After changing example tokens or an exporter, run
  `dtkn build --config examples/<name>/dtkn.toml` for each example it affects;
  the CLI tests fail when an `examples/<name>/build` is stale.
- Record user-visible changes in `CHANGELOG.md`.

## Validation

Work in the Nix shell, which provides the pinned Rust, `just`, `rumdl` for
Markdown, `biome` for JSON, `taplo` for TOML, and `mdbook` for the guide:

```sh
nix develop
just fmt                     # Rust, Markdown, JSON, and TOML
PROPTEST_CASES=2048 just qc  # formatting, TOML, Clippy, tests, API docs, and the guide
```

Biome skips the conformance suite and each `examples/<name>/build`. The library
supports Rust 1.88; CI checks it with `cargo +1.88 test --locked --workspace`,
with `--all-targets` and then `--doc`. Before a release,
`cargo package --locked --workspace` should pass. Report only checks that
actually ran.
