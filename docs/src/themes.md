# Themes and modifiers

A theme changes the values of some tokens and keeps their names. `color.text` is
dark gray in a light theme and nearly white in a dark one. In dtkn, each theme
is a token file, and a **resolver document** says how the files fit together.

## The files

`dtkn init --themes` creates a project with a light and a dark theme:

| File                   | Holds                                             |
| ---------------------- | ------------------------------------------------- |
| `tokens/palette.json`  | the raw colors, such as `palette.gray.900`        |
| `tokens/light.json`    | `color.text`, `color.background`, and so on       |
| `tokens/dark.json`     | the same names, with colors for the dark theme    |
| `tokens.resolver.json` | the resolver document, which combines the files   |
| `dtkn.toml`            | what to build                                     |

The light and dark files refer to the palette, even though it is in another
file. In `light.json`, `color.text` is `{palette.gray.900}`. In `dark.json`, it
is `{palette.gray.50}`.

## The resolver document

This is `tokens.resolver.json`:

```json
{
  "version": "2025.10",
  "sets": {
    "palette": { "sources": [{ "$ref": "tokens/palette.json" }] }
  },
  "modifiers": {
    "theme": {
      "contexts": {
        "light": [{ "$ref": "tokens/light.json" }],
        "dark": [{ "$ref": "tokens/dark.json" }]
      },
      "default": "light"
    }
  },
  "resolutionOrder": [
    { "$ref": "#/sets/palette" },
    { "$ref": "#/modifiers/theme" }
  ]
}
```

It has three parts:

- **`sets`** are files that are used whatever you choose. Here, that is the
  palette.
- **`modifiers`** are choices. This project has one, `theme`, and its options
  are called **contexts**: `light` and `dark`. `default` is the one dtkn uses
  when you don't choose.
- **`resolutionOrder`** is the order the files are combined in. If two files
  define the same token, the later one wins.

File paths are relative to the resolver document. You can use a resolver
document anywhere dtkn asks for a token file, except in `dtkn migrate`.

## See one theme

Use `--input`, or `-i`, to choose a context:

```sh
dtkn list tokens.resolver.json -i theme=dark
```

`dtkn list`, `dtkn resolve`, and `dtkn export` take this option.

A modifier always has one context in use. If it has no `default`, you must
choose one each time, and dtkn reports an error if you don't.

If your sets already have every token, and a modifier only replaces some of
them, you can give it an empty context, such as `"none": []`. Choosing `none`
then gives you the sets alone.

## Choose how to write the CSS

Your token files stay the same either way, with one for light and one for dark.
What you choose is how the CSS holds the two themes:

- **[Separate CSS files](#write-separate-css-files).** `tokens.css` has every
  token in the light theme. Two small files then replace the colors when the
  page is dark. This works in older browsers, and any token can change with the
  theme, including sizes.
- **[One CSS file](#put-both-themes-in-one-file).** Each color holds its light
  and dark values together, so the page loads a single file. Only colors can
  change with the theme, and it needs a browser from May 2024 or later.

`dtkn init --themes` sets up separate files. If you aren't sure, keep those. You
can switch later by changing only `dtkn.toml` and your page.

## Write separate CSS files

Each `[[outputs]]` table in `dtkn.toml` writes one file. Two settings decide
which tokens go in it, in this order:

1. **`inputs` chooses the theme.** dtkn combines the sets with the context you
   choose, which gives every token one value. If you leave it out, dtkn uses the
   default, which is `light` here.
2. **`include` chooses which of those tokens to write.** It looks only at their
   names, so it doesn't matter whether a token came from a set or a modifier. If
   you leave it out, dtkn writes all of them.

The first output uses neither, so it has every token in the light theme. The
second has only the colors, in the dark theme:

```toml
# Every token, in the light theme.
[[outputs]]
path = "build/tokens.css"
format = "css"

# The colors that change in the dark theme.
[[outputs]]
path = "build/dark.css"
format = "css"
selector = "[data-theme=dark]"
inputs = { theme = "dark" }
include = ["color"]
```

The palette is the same in both themes, so `dark.css` leaves it out:

```css
[data-theme=dark] {
  --color-background: var(--palette-gray-950);
  --color-surface: var(--palette-gray-900);
  --color-border: var(--palette-gray-700);
  --color-text: var(--palette-gray-50);
  --color-accent: var(--palette-blue-400);
  --color-on-accent: var(--palette-gray-950);
}
```

The palette variables are in `tokens.css`, so a page needs both files.

## Follow the system setting

The project has a third output, `build/dark-system.css`. It applies the dark
theme when the visitor's system is set to dark and the page hasn't chosen a
theme:

```toml
[[outputs]]
path = "build/dark-system.css"
format = "css"
selector = ":root:not([data-theme])"
media = "(prefers-color-scheme: dark)"
inputs = { theme = "dark" }
include = ["color"]
```

Load all three files:

```css
@import "./build/tokens.css";
@import "./build/dark-system.css";
@import "./build/dark.css";
```

The page now follows the system. To choose a theme yourself, set
`data-theme="light"` or `data-theme="dark"` on the `<html>` element.

## Put both themes in one file

CSS has a function, `light-dark()`, that holds a light and a dark color, and the
browser picks one. With it, one output can replace all three files. Give the
modifier a context for light and one for dark:

```toml
[[outputs]]
path = "build/tokens.css"
format = "css"
inputs = { theme = { light = "light", dark = "dark" } }
```

`light` and `dark` on the left are settings. The names on the right are your
contexts, so with other names it could be `{ light = "paper", dark = "ink" }`.

Colors that differ have both values, and everything else is written once:

```css
:root {
  /* … */

  --color-background: light-dark(var(--palette-white), var(--palette-gray-950));
  --color-surface: light-dark(var(--palette-gray-50), var(--palette-gray-900));

  /* … */
}
```

Colors inside shadows, borders, and gradients work too, and so does the
`tailwind` format.

If keeping every reference would make two colors refer to each other, dtkn
writes the value of one of them.

The browser chooses by the `color-scheme` of the page, so your own CSS must set
it. **Without it, everyone gets the light colors.** This follows the system,
unless an element has `data-theme`:

```css
:root {
  color-scheme: light dark;
}

[data-theme="light"] {
  color-scheme: light;
}

[data-theme="dark"] {
  color-scheme: dark;
}
```

### Browsers

`light-dark()` needs Chrome 123, Firefox 120, or Safari 17.5. In older browsers,
these colors don't work at all, so use separate CSS files if you support them.

### If more than colors change

`light-dark()` can hold only colors. If a size also changes in the dark theme,
dtkn reports it and writes nothing:

```console
$ dtkn build
build/tokens.css: space.gap differs between light and dark in something other than color, which light-dark() cannot write
```

You can go back to separate CSS files, or write only that token separately.
Leave it out of this output with `exclude = ["space.gap"]`, then add an output
for each theme with `include = ["space.gap"]`.

## Add another theme

Create a token file for the theme, then add it as a context:

```json
"contexts": {
  "light": [{ "$ref": "tokens/light.json" }],
  "dark": [{ "$ref": "tokens/dark.json" }],
  "high-contrast": [{ "$ref": "tokens/high-contrast.json" }]
}
```

Then add an output for it to `dtkn.toml`:

```toml
[[outputs]]
path = "build/high-contrast.css"
format = "css"
selector = "[data-theme=high-contrast]"
inputs = { theme = "high-contrast" }
include = ["color"]
```

This also works if your light and dark themes share a file: load
`high-contrast.css` after it.

You choose all of these names. `theme`, `light`, and `dark` have no special
meaning to dtkn.

## Add another modifier

A project can have several modifiers. For example, you could add a `density`
modifier with the contexts `comfortable` and `compact`, and choose it separately
from the theme. An output can choose both:

```toml
inputs = { theme = "dark", density = "compact" }
```

The [`design-system` example](examples.md#design-system) is set up this way.

## Check every theme

`dtkn check` tests every combination of contexts, so you don't have to run it
for each theme. If a problem appears only in some of them, it says which:

```console
$ dtkn check
with theme=dark:
tokens/dark.json:6:15: color.text: has a contrast ratio of 1.92:1 against color.background, less than the 4.5:1 that WCAG 2.2 AA requires [low-contrast]
tokens/dark.json:6:15: color.text: has a contrast ratio of 1.69:1 against color.surface, less than the 4.5:1 that WCAG 2.2 AA requires [low-contrast]
1 of 1 documents have problems
```

Two lint rules are most useful for themes, and `dtkn init --themes` turns both
on. [`low-contrast`](lints.md#low-contrast) checks that text is readable in each
theme. [`incomplete-context`](lints.md#incomplete-context) finds a token that
you added to one theme and forgot in another.
