# Benchmarks

Run every benchmark, or one target, in Cargo's benchmark profile:

```sh
cargo bench
cargo bench --bench parse
cargo bench --bench resolve
```

Run one group, or run each benchmark once without timing it, which
`cargo test --all-targets` also does:

```sh
cargo bench --bench parse -- 'dtkn/parse/pointer_chain'
cargo bench -- --test
```

Criterion saves measurements under `target/criterion`. Group names start with
`dtkn/`. Each document is created before timing starts, so a measurement covers
reading the JSON text and the tokens. Each is also checked first, so that a
benchmark never times an error.

## Workloads

Documents come from [support/documents.rs](support/documents.rs).

| Group                        | Document                                                                     | Sizes                   |
| ---------------------------- | ---------------------------------------------------------------------------- | ----------------------- |
| `dtkn/parse/palette`         | Hues of 12 color steps, with a surface, text, border, and shadow role each   | 10, 100, and 1,000 hues |
| `dtkn/parse/reference_chain` | Number tokens, each referring to the one before                              | 10, 100, and 1,000      |
| `dtkn/parse/pointer_chain`   | Borders whose parts are JSON Pointers into the border before                 | 10, 100, and 1,000      |
| `dtkn/parse/extends_chain`   | Groups, each extending the one before and adding a token                     | 10, 100, and 300        |
| `dtkn/resolve/themes`        | The palette in one file, and light and dark themes that replace its surfaces | 10, 100, and 1,000 hues |

A palette hue has 16 tokens, so 1,000 hues make 16,000. Level `n` of the
`$extends` chain copies the `n + 9` tokens above it, so 300 levels make about
45,000 tokens.

## Timing and throughput

Throughput counts the tokens written in the document: 16 for each hue, and one
for each link of a chain or level of `$extends`.
