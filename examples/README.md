# Examples

Five projects, from the smallest to a whole design system. Each has the files
that `dtkn build` writes in `build/`, so you can compare the tokens with the
result.

| Example                          | Shows                                                                        |
| -------------------------------- | ---------------------------------------------------------------------------- |
| [`basic`](basic)                 | One token file written as CSS. This is what `dtkn init` creates.             |
| [`themes`](themes)               | A light and a dark theme. This is what `dtkn init --themes` creates.         |
| [`tailwind`](tailwind)           | A Tailwind CSS v4 theme, including text styles.                              |
| [`design-system`](design-system) | A larger system with `light-dark()` colors, two densities, and strict lints. |
| [`migrate`](migrate)             | A token file written for an earlier draft, to try `dtkn migrate` on.         |

To build one, run `dtkn build` in its directory, or name its `dtkn.toml` from
here:

```sh
dtkn build --config examples/themes/dtkn.toml
```

If you haven't installed the command, use `cargo run -p dtkn-cli --` in place of
`dtkn`. A test keeps the built files up to date.
