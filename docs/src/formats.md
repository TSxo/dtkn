# Output formats

dtkn writes six formats:

| Format                                   | What you get                                       | References       |
| ---------------------------------------- | -------------------------------------------------- | ---------------- |
| [`css`](#css)                            | CSS custom properties                              | kept, as `var()` |
| [`tailwind`](#tailwind)                  | a Tailwind CSS v4 theme                            | kept, as `var()` |
| [`js`](#javascript-and-typescript)       | a JavaScript module                                | replaced         |
| [`ts`](#javascript-and-typescript)       | a TypeScript module, with exact types              | replaced         |
| [`json`](#json)                          | a flat list of paths and values                    | replaced         |
| [`dtcg`](#dtcg)                          | a DTCG token file that needs no further processing | replaced         |

"Kept" means that a token that refers to another still does in the output. If
you override `--color-text` in CSS, everything that refers to it changes too.
"Replaced" means that the output has the final value.

To try a format, use `dtkn export`:

```sh
dtkn export tokens.json --format css
```

To write files with `dtkn build`, add them to
[`dtkn.toml`](configuration.md#outputs).

Most examples on this page use this token file, in which `gap` refers to
`space.sm`:

```json
{
  "space": {
    "$type": "dimension",
    "sm": { "$value": { "value": 4, "unit": "px" } }
  },
  "gap": { "$value": "{space.sm}" }
}
```

## CSS

```css
:root {
  --space-sm: 4px;

  --gap: var(--space-sm);
}
```

A token's name is its path, with hyphens instead of dots. A group's `$root`
token takes the name of the group. If two tokens would get the same name, such
as `space.x-large` and `space-x.large`, dtkn reports an error.

dtkn puts a blank line between groups, so that a long file is easier to read.
Each type style also gets its own block, because it becomes several properties.
Tailwind themes are written in the same way. Style Dictionary puts no blank
lines between groups.

You can change the `selector`, add a `prefix`, or put the rule in a `media`
query. See [Outputs](configuration.md#outputs).

Light and dark colors can share a file, with `light-dark()`. See
[Put both themes in one file](themes.md#put-both-themes-in-one-file).

Each type of token is written like this:

| Type                    | CSS                                                                        |
| ----------------------- | -------------------------------------------------------------------------- |
| `color`                 | `oklch(0.2 0.02 250)`, `color(display-p3 1 0 0)`, or `hsl(210 50% 40%)`    |
| `dimension`, `duration` | `16px`, `1.5rem`, `200ms`                                                  |
| `number`, `fontWeight`  | `1.5`, `600`                                                               |
| `fontFamily`            | `"Inter Variable", system-ui`                                              |
| `cubicBezier`           | `cubic-bezier(0.2, 0, 0, 1)`                                               |
| `strokeStyle`           | `solid`, or `dashed` for a custom dash pattern                             |
| `border`                | `1px solid color(srgb 0 0 0)`                                              |
| `transition`            | `200ms cubic-bezier(0.2, 0, 0, 1) 0ms`                                     |
| `shadow`                | the shadows, separated by commas, with `inset` where it is set             |
| `gradient`              | the color stops, such as `oklch(…) 0%, oklch(…) 100%`                      |
| `typography`            | five properties, such as `--heading-font-family` and `--heading-font-size` |

Some of these need explaining:

- **Colors** stay in the color space you wrote them in.
- **Dash patterns** have no equivalent in CSS, so the exact pattern is lost.
- **Gradients** need a CSS function around them, because a gradient token has no
  direction: `linear-gradient(90deg, var(--fade))`.
- **Type styles** are split up, because CSS has no variable that can hold all of
  one.
- **References inside a value** are kept too, as in
  `1px solid var(--palette-gray-900)`. A reference to only part of another
  token, such as one component of a color, is replaced with its value.

## Tailwind

Tailwind CSS v4 creates its classes from CSS variables, and the start of each
variable's name decides which classes you get. For example, `--color-brand`
gives you `bg-brand` and `text-brand`, and `--spacing-gutter` gives you
`p-gutter`. Tailwind calls `color` and `spacing` **namespaces**.

You tell dtkn which of your groups goes in each namespace:

```toml
[[outputs]]
path = "build/theme.css"
format = "tailwind"

[outputs.namespaces]
color = "color"
spacing = "space"
text = "type"
```

Here, tokens in the `space` group go in Tailwind's `spacing` namespace, so
`space.gutter` becomes `--spacing-gutter`.

With `dtkn export`, use `--namespace` for each one. This is the
[`tailwind` example](https://github.com/TSxo/dtkn/tree/HEAD/examples/tailwind):

```console
$ dtkn export tokens.json --format tailwind \
    --namespace color=color --namespace spacing=space --namespace text=type
@theme {
  --color-brand-50: oklch(0.97 0.02 285);
  --color-brand-500: oklch(0.6 0.2 285);
  --color-brand-700: oklch(0.45 0.2 285);

  --color-gray-900: oklch(0.2 0.02 285);

  --spacing-gutter: 1.5rem;
  --spacing-section: 4rem;

  --text-body: 1rem;
  --text-body--line-height: 1.5;
  --text-body--letter-spacing: 0px;
  --text-body--font-weight: 400;

  --text-headline: 2.25rem;
  --text-headline--line-height: 1.1;
  --text-headline--letter-spacing: -0.5px;
  --text-headline--font-weight: 600;
}
```

Import the file into your main stylesheet, after Tailwind:

```css
@import "tailwindcss";
@import "./build/theme.css";
```

Some things to know:

- Only groups listed in `namespaces` are written. If a token refers to one in
  another group, dtkn writes the value instead.
- Each of Tailwind's namespaces accepts certain types, such as colors in `color`
  and shadows in `shadow`. dtkn reports a token that doesn't fit.
- References in `breakpoint` and `container` are always written as values,
  because CSS can't use variables in media queries and container queries.
- Shadows in `drop-shadow` and `text-shadow` can't have a spread or be inset,
  because CSS has neither there. dtkn leaves out a spread of zero, and reports
  any other. A token in `drop-shadow` can have only one shadow.
- Shadows in `inset-shadow` must have `inset` set to `true`. Tailwind doesn't
  make them inset for you.
- Type styles go in `text`. Tailwind's text classes don't set a font family, so
  put your font families in `font`.
- If a token is in two listed groups, the inner group is used. You can't list
  the same group twice.
- A group's `$root` token gets the namespace as its name, such as `--spacing`.
- A light and a dark theme can share the file, with `light-dark()`. See
  [Put both themes in one file](themes.md#put-both-themes-in-one-file).
- You can also use a namespace that Tailwind doesn't have. It accepts any type
  except type styles.

## JavaScript and TypeScript

Both formats export an object named `tokens`, nested in the same way as your
token file. This is the TypeScript version:

```ts
export const tokens = {
  "space": {
    "sm": {
      "value": 4,
      "unit": "px"
    }
  },
  "gap": {
    "value": 4,
    "unit": "px"
  }
} as const;

export type Tokens = typeof tokens;
```

The JavaScript version is the same without `as const` and the `Tokens` type.

Values are objects, as in the token file, so you read a size with
`tokens.space.sm.value`. A group's `$root` token keeps its name, as in
`tokens.color.accent.$root`.

## JSON

A flat object, with each token's full path as the key:

```json
{
  "space.sm": {
    "value": 4,
    "unit": "px"
  },
  "gap": {
    "value": 4,
    "unit": "px"
  }
}
```

If you want nested groups, use `dtcg`.

## DTCG

A token file in the same format as your source, but with every reference
replaced and a `$type` on every token. Use it for tools that read DTCG files but
can't follow references. `dtkn resolve` prints the same thing.

```json
{
  "space": {
    "sm": {
      "$type": "dimension",
      "$value": {
        "value": 4,
        "unit": "px"
      }
    }
  },
  "gap": {
    "$type": "dimension",
    "$value": {
      "value": 4,
      "unit": "px"
    }
  }
}
```
