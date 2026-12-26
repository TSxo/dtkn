# Configuration

`dtkn.toml` tells dtkn which tokens to read, which files to write, and which
lint rules to run. `dtkn build` and `dtkn check` look for it in the current
directory. To use one somewhere else, pass `--config path/to/dtkn.toml`.

This example works with the project that `dtkn init --themes` creates:

```toml
# The tokens to read.
source = "tokens.resolver.json"

# Every token as CSS, in the light theme.
[[outputs]]
path = "build/tokens.css"
format = "css"

# The colors as CSS, in the dark theme.
[[outputs]]
path = "build/dark.css"
format = "css"
selector = "[data-theme=dark]"
inputs = { theme = "dark" }
include = ["color"]

# The colors as a Tailwind theme.
[[outputs]]
path = "build/theme.css"
format = "tailwind"
namespaces = { color = "color" }

# Colors may refer to the palette, but the palette may not refer to colors.
[lint]
tiers = ["palette", "color"]

[lint.rules]
tier-order = "deny"

# Text must be readable on the background.
[lint.rules.low-contrast]
level = "deny"
pairs = [
  { foreground = "color.text", background = "color.background" },
]
```

All paths are relative to the directory that `dtkn.toml` is in. If you misspell
a setting, dtkn reports it instead of ignoring it.

## Main settings

| Setting   | Type            | Description                                                                                      |
| --------- | --------------- | ------------------------------------------------------------------------------------------------ |
| `source`  | string          | **Required.** The token file or [resolver document](themes.md) to read.                          |
| `upgrade` | boolean         | Accept values from [earlier drafts](earlier-drafts.md), such as `"16px"`. `false` by default.    |
| `outputs` | list of tables  | The files to write. See [Outputs](#outputs).                                                     |
| `lint`    | table           | The lint rules to run. See [Lint](#lint). Without it, `dtkn build` runs no lint rules.           |

## Outputs

Add an `[[outputs]]` table for each file that `dtkn build` should write.

| Setting      | Type            | Used by    | Description                                                                                       |
| ------------ | --------------- | ---------- | ------------------------------------------------------------------------------------------------- |
| `path`       | string          | all        | **Required.** The file to write. Missing directories are created. Each output needs its own path. |
| `format`     | string          | all        | **Required.** `css`, `tailwind`, `js`, `ts`, `json`, or `dtcg`.                                   |
| `inputs`     | table           | all        | The context to use for each modifier, such as `{ theme = "dark" }`. See [Inputs](#inputs).        |
| `include`    | list of strings | all        | Write only the tokens that match these [patterns](#patterns).                                     |
| `exclude`    | list of strings | all        | Leave out the tokens that match these [patterns](#patterns).                                      |
| `selector`   | string          | `css`      | The CSS selector. `:root` by default.                                                             |
| `media`      | string          | `css`      | A media query to put the rule in, such as `"(prefers-color-scheme: dark)"`.                       |
| `prefix`     | string          | `css`      | A prefix for every name. `"ds"` gives `--ds-color-text`. Don't start it with a hyphen.            |
| `namespaces` | table           | `tailwind` | **Required for Tailwind.** Which group goes in each [namespace](formats.md#tailwind).             |

With only `path` and `format`, an output has every token, and uses the default
context of each modifier.

`inputs` and `include` do different jobs. `inputs` decides which **values** the
tokens have, by choosing a theme, for example. `include` and `exclude` then
decide which **tokens** are written, by name.

If `namespaces` has several entries, give it a table of its own, after the
output's other settings:

```toml
[[outputs]]
path = "build/theme.css"
format = "tailwind"

[outputs.namespaces]
color = "color"
spacing = "space"
```

### Inputs

`inputs` chooses a context for each modifier of a
[resolver document](themes.md). The name comes from the specification. A
modifier that you leave out uses its default, and if it has none, dtkn reports
an error:

```toml
inputs = { theme = "dark", density = "compact" }
```

For `css` and `tailwind`, a modifier can have a context for light and one for
dark. Colors that differ are then written with `light-dark()`:

```toml
inputs = { theme = { light = "light", dark = "dark" }, density = "compact" }
```

`light` and `dark` on the left are settings, and the names on the right are your
contexts. Your own CSS must also set `color-scheme`. See
[Put both themes in one file](themes.md#put-both-themes-in-one-file).

`light-dark()` holds only two colors. If you have another theme, such as
`sepia`, give it an output of its own with `inputs = { theme = "sepia" }`. See
[Add another theme](themes.md#add-another-theme).

### Patterns

A pattern picks tokens by path. If it names a group, it matches everything in
the group. `*` stands for any one name:

| Pattern         | Matches                                                    |
| --------------- | ---------------------------------------------------------- |
| `color`         | every token in `color`, such as `color.text.default`       |
| `color.text`    | `color.text`, or every token in it if it is a group        |
| `palette.*.500` | step 500 of every palette, such as `palette.blue.500`      |

If an output's pattern matches nothing, dtkn reports an error, because it is
probably a typo.

### References to tokens you leave out

An output can have a token whose reference points to one you left out. What dtkn
writes depends on the format:

- **CSS** still uses `var()`, such as `var(--palette-gray-900)`. Make sure the
  page also loads the stylesheet with that variable.
- **Tailwind** uses `var()` if the token's group is listed in `namespaces`.
  Otherwise, it writes the value.
- **The other formats** always write values.

## Lint

Add a `[lint]` table to run [lint rules](lints.md) with `dtkn build` and
`dtkn check`. An empty table is enough to run the default rules.

| Setting | Type            | Description                                                                               |
| ------- | --------------- | ----------------------------------------------------------------------------------------- |
| `tiers` | list of strings | The layers of your design system, from the most basic up, such as `["palette", "color"]`. |
| `rules` | table           | The level of each rule. See [Rule levels](#rule-levels).                                  |

Three rules need `tiers`: `tier-order`, `raw-value`, and `unused-token`. Each
tier is a [pattern](#patterns). If a token matches more than one, it belongs to
the first.

### Rule levels

Set a rule to one of three levels in `[lint.rules]`:

| Level   | What happens                                                                 |
| ------- | ---------------------------------------------------------------------------- |
| `allow` | The rule is off.                                                             |
| `warn`  | dtkn prints a warning and carries on.                                        |
| `deny`  | dtkn prints an error. `dtkn check` fails, and `dtkn build` writes nothing.   |

```toml
[lint.rules]
duplicate-key = "deny"
empty-group = "allow"
```

A rule you don't set uses its default. Most are `warn`; `raw-value` and
`unused-token` are `allow`.

### Rule settings

To give a rule more than a level, write it as its own table:

```toml
[lint.rules.raw-value]
level = "warn"
exclude = ["color.overlay"]
```

| Setting   | Used by        | Description                                                                      |
| --------- | -------------- | -------------------------------------------------------------------------------- |
| `level`   | all            | **Required.** `allow`, `warn`, or `deny`.                                        |
| `include` | all            | Report only tokens and groups that match these [patterns](#patterns).            |
| `exclude` | all            | Don't report tokens and groups that match these [patterns](#patterns).           |
| `pairs`   | `low-contrast` | The colors to compare. See [`low-contrast`](lints.md#low-contrast).              |
| `wcag`    | `low-contrast` | The contrast to require, `"AA"` or `"AAA"`. `"AA"` by default.                   |

dtkn tells you when a setting has no effect, such as a pattern that matches
nothing, or `tier-order` turned on without `tiers`.

## Editor support

dtkn has a JSON Schema for `dtkn.toml`. With it, your editor can suggest
settings, explain them, and underline mistakes. In VS Code, install the Even
Better TOML extension.

Download
[`dtkn.schema.json`](https://github.com/TSxo/dtkn/blob/HEAD/crates/dtkn-cli/dtkn.schema.json),
put it next to your `dtkn.toml`, and name it on the first line:

```toml
#:schema ./dtkn.schema.json
source = "tokens.json"
```

The extension uses [Taplo][taplo], which can also check the file from the
command line:

```sh
taplo lint dtkn.toml
```

If you have several `dtkn.toml` files, you can name the schema once, in a
`.taplo.toml` at the top of your repository:

```toml
[[rule]]
include = ["**/dtkn.toml"]
schema = { path = "dtkn.schema.json" }
```

Run `taplo lint` from that directory, because Taplo looks for the schema in the
directory it runs in.

[taplo]: https://taplo.tamasfe.dev
