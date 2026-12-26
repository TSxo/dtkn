# Design system

A design system for a web app, laid out as a team might keep it: one file for
each kind of token, in directories by purpose.

```text
tokens/
├── ref/                  reference tokens: the raw values
│   ├── color.json        gray, blue, red, green, and amber palettes in Oklch,
│   │                     and a brand color in sRGB with its hex fallback
│   ├── motion.json       durations and easing curves
│   ├── size.json         the size and corner radius scales
│   └── typeface.json     font families, weights, and sizes
├── sys/                  system tokens that are the same in every theme
│   ├── color.json        a gradient, and a deprecated alias
│   ├── motion.json       transitions
│   ├── shape.json        borders, one with a dash pattern
│   ├── space.json        spacing between elements
│   └── typography.json   type styles
├── theme/
│   ├── light/
│   │   ├── color.json      surface, text, border, accent, and status colors
│   │   └── elevation.json  shadows
│   └── dark/               the same for the dark theme
│       ├── color.json
│       └── elevation.json
└── density/
    ├── comfortable.json    control and card padding, and control height
    └── compact.json        the same, tighter
```

- [`tokens.resolver.json`](tokens.resolver.json) combines the files. It has two
  modifiers, `theme` and `density`.
- [`dtkn.toml`](dtkn.toml) lists the files to build and the lint rules to run.
- [`app.css`](app.css) imports the built CSS, as an app would.

## Two kinds of token

Every token is in one of two groups, named as in Material Design:

- **`ref`** (reference) holds the raw values, such as `ref.palette.gray.900`.
- **`sys`** (system) holds the tokens that products use. For example,
  `sys.color.text.default` refers to `{ref.palette.gray.900}`.

The group is part of every name, so in CSS you can tell `--ref-palette-gray-900`
from `--sys-color-text-default`.

A group can be spread over several files. Most of `sys.color` comes from the
theme, but `sys.color.link` is in `sys/color.json`. A token can also refer to
one in any other file, because dtkn combines the files before it follows
references.

## What the build checks

`dtkn build` and `dtkn check` fail if:

- a `ref` token refers to a `sys` token
- a `sys` token, other than a shadow, has a raw value instead of a reference
- one theme or density is missing a token that another has
- any of 12 color pairs is too hard to read in either theme
- a token refers to a deprecated token, or a key is written twice

## Try it

Run these from the top of the repository. If you haven't installed the command,
use `cargo run -p dtkn-cli --` in place of `dtkn`.

```sh
# Check every combination of theme and density.
dtkn check --config examples/design-system/dtkn.toml

# Show the tokens for one combination.
dtkn list examples/design-system/tokens.resolver.json -i theme=dark -i density=compact

# Print only the dark theme's colors as CSS.
dtkn export examples/design-system/tokens.resolver.json -i theme=dark -f css \
  --selector '[data-theme=dark]' --include sys.color

# Build every file, or check that they are up to date.
dtkn build --config examples/design-system/dtkn.toml
dtkn build --config examples/design-system/dtkn.toml --check
```

## What it builds

```text
build/
├── css/
│   ├── ref/
│   │   ├── _ref-color.css       ref.palette
│   │   ├── _ref-motion.css      ref.duration, ref.easing
│   │   ├── _ref-size.css        ref.size, ref.radius
│   │   └── _ref-typeface.css    ref.font
│   ├── sys/
│   │   ├── _sys-color.css       sys.color, sys.gradient
│   │   ├── _sys-motion.css      sys.motion
│   │   ├── _sys-shape.css       sys.border, sys.shadow
│   │   ├── _sys-space.css       sys.space
│   │   └── _sys-typography.css  sys.type
│   └── themes/
│       └── _compact.css         sys.space.inset, sys.space.control-height
├── theme.css                    a Tailwind v4 @theme block
├── tokens.json                  every token, by its path
└── tokens.ts                    a TypeScript module
```

The files in `ref/` and `sys/` use `var()` for references, so a page needs to
load all of them.

### Light and dark

Colors and shadows that differ between the themes have both values, such as
`light-dark(var(--ref-palette-gray-900), var(--ref-palette-gray-50))`. The
browser picks one from the page's `color-scheme`, which `app.css` sets. The page
follows the system, unless an element has `data-theme="light"` or
`data-theme="dark"`.

This needs a browser from May 2024 or later. The [`themes`](../themes) example
writes a file for each theme instead, which works in older browsers too.

### Density

The files have the comfortable density. `_compact.css` changes the padding and
control height for an element with `data-density="compact"`, in either theme.

`theme.css`, `tokens.json`, and `tokens.ts` each work without the other files.
`tokens.json` and `tokens.ts` have a final value for every token. `theme.css`
has the groups that `dtkn.toml` puts in Tailwind's namespaces, so
`sys.color.text.default` becomes `--color-text-default`. It has both themes, and
needs the same `color-scheme` as the other CSS.
