# Examples

The repository's
[`examples` directory](https://github.com/TSxo/dtkn/tree/HEAD/examples) has five
projects. Each has a README, a `dtkn.toml`, and the files that `dtkn build`
writes, so you can compare the tokens with the result.

| Example         | Shows                                                                        |
| --------------- | ---------------------------------------------------------------------------- |
| `basic`         | One token file written as CSS. This is what `dtkn init` creates.             |
| `themes`        | A light and a dark theme. This is what `dtkn init --themes` creates.         |
| `tailwind`      | A Tailwind CSS v4 theme, including text styles.                              |
| `design-system` | A larger system with `light-dark()` colors, two densities, and strict lints. |
| `migrate`       | A token file written for an earlier draft, to try `dtkn migrate` on.         |

To build one, run `dtkn build` in its directory.

## design-system

This example shows one way to organize a large set of tokens: a file for each
kind of token, in directories by purpose.

```text
tokens/
├── ref/             raw palettes, sizes, type, and motion
├── sys/             tokens that are the same in every theme and density
├── theme/
│   ├── light/       colors and shadows
│   └── dark/
└── density/
    ├── comfortable.json
    └── compact.json
```

Every token is in one of two groups, named as in Material Design:

- **`ref`** (reference) holds the raw values, such as `ref.palette.gray.900`.
- **`sys`** (system) holds the tokens that products use. For example,
  `sys.color.text.default` refers to `{ref.palette.gray.900}`.

The build fails if:

- a `ref` token refers to a `sys` token
- a `sys` token, other than a shadow, has a raw value instead of a reference
- one theme or density is missing a token that another has
- any of 12 color pairs is too hard to read in either theme
- a token refers to a deprecated token, or a key is written twice

The CSS is split into small files. Colors and shadows have
[both themes in one file](themes.md#put-both-themes-in-one-file). `_compact.css`
has only what changes in the compact density, and works with either theme.
