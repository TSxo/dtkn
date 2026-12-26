# Getting started

This page creates a small project, builds a stylesheet from it, and shows what
happens when a token is wrong. If you already have token files, skip to
[Starting from tokens you have](#starting-from-tokens-you-have).

## Create a project

```console
$ dtkn init my-tokens
wrote my-tokens/dtkn.toml
wrote my-tokens/tokens.json
run `dtkn build` in my-tokens to write the outputs in dtkn.toml
```

`tokens.json` holds the tokens: colors, spacing, a corner radius, fonts, and a
duration. The colors come in two groups. `palette` has the raw colors, and
`color` says what each one is for:

```json
"color": {
  "$type": "color",
  "text": { "$value": "{palette.gray.900}" },
  "background": { "$value": "{palette.white}" },
  "accent": { "$value": "{palette.blue.600}" }
}
```

A value in curly braces is a reference to another token.

`dtkn.toml` tells dtkn which file to read, what to write, and what to check:

```toml
source = "tokens.json"

[[outputs]]
path = "build/tokens.css"
format = "css"

[lint.rules.low-contrast]
level = "deny"
pairs = [
  { foreground = "color.text", background = "color.background" },
]
```

The last section stops the build if the text color is too faint to read on the
background.

## Build it

```console
$ cd my-tokens
$ dtkn build
wrote build/tokens.css
```

`build/tokens.css` has one custom property for each token. References become
`var()`:

```css
:root {
  --palette-white: color(srgb 1 1 1);

  --palette-gray-900: oklch(0.21 0.02 265);

  --palette-blue-600: oklch(0.55 0.2 263);

  --color-text: var(--palette-gray-900);
  --color-background: var(--palette-white);
  --color-accent: var(--palette-blue-600);

  /* … */
}
```

Load the file in your page and use `var(--color-text)` in your styles. After you
change a token, run `dtkn build` again.

## When something is wrong

`dtkn check` looks for problems without writing anything. If you misspell `gray`
in a reference, it shows you where:

```console
$ dtkn check
tokens.json:10:15: color.text: refers to palette.grey.900, which is not a token
1 of 1 documents have problems
```

The problem is on line 10, column 15, in the token `color.text`.

`dtkn build` makes the same checks first, and writes nothing if one fails. Here
the text color has been made too light:

```console
$ dtkn build
tokens.json:10:15: color.text: has a contrast ratio of 1.86:1 against color.background, less than the 4.5:1 that WCAG 2.2 AA requires [low-contrast]
1 of 1 documents have problems
```

The name in brackets is the [lint rule](lints.md) that found the problem.

## Choose other formats

dtkn can write `css`, `tailwind`, `js`, `ts`, `json`, and `dtcg`. Name the ones
you want when you create the project:

```sh
dtkn init --format css,tailwind,ts
```

You can also add an output to `dtkn.toml` later:

```toml
[[outputs]]
path = "build/tokens.ts"
format = "ts"
```

[Output formats](formats.md) shows what each one looks like.

## Start with a dark theme

To start with a light and a dark theme, use `--themes`:

```console
$ dtkn init --themes
wrote ./dtkn.toml
wrote ./tokens.resolver.json
wrote ./tokens/palette.json
wrote ./tokens/light.json
wrote ./tokens/dark.json
run `dtkn build` to write the outputs in dtkn.toml
```

[Themes and modifiers](themes.md) explains these files.

## Starting from tokens you have

Point `--source` at your token file. dtkn writes a `dtkn.toml` for it and leaves
your tokens alone:

```console
$ dtkn init --source tokens.json --format css,tailwind
wrote ./dtkn.toml
run `dtkn build` to write the outputs in dtkn.toml
```

dtkn reads your tokens first, and sets up `dtkn.toml` to suit them:

- **Tailwind:** it looks for groups with common names, such as `color` and
  `space`, and connects them to Tailwind's theme. If it finds none, it leaves
  the Tailwind output commented out for you to fill in.
- **Older values:** if your file has values such as `"#0066ff"` or `"16px"`, it
  sets `upgrade = true` so that dtkn can read them. See
  [Earlier drafts](earlier-drafts.md).
- **Themes with no default:** if you use a resolver document and one of its
  modifiers has no default, each output has to choose a context. It fills in the
  first one as `inputs`.
- **Lint rules:** it leaves these commented out, because the contrast check
  needs the names of your own colors. Run `dtkn check --lint tokens.json` to see
  what the other rules find.

If your tokens have mistakes, dtkn still writes `dtkn.toml` and shows you the
first one. Run `dtkn check` to see the rest.

You can put `dtkn.toml` in another directory. This creates `apps/web/dtkn.toml`,
which reads `../../design/tokens.json`:

```sh
dtkn init apps/web --source design/tokens.json
```

If you plan to add themes later, add `--resolver`. It also creates
`tokens.resolver.json`, the file that [themes](themes.md) are added to.

`dtkn init` never overwrites a file. If one it needs to create is already there,
it stops and writes nothing.

## Check tokens in CI

`dtkn build` and `dtkn check` exit with status 1 when they find a problem, which
fails a CI job. If you commit the built files, use this command to make sure
they are up to date:

```sh
dtkn build --check
```

It writes nothing, and fails if a file is missing or differs from what
`dtkn build` would write. On GitHub, `dtkn check --format github` marks each
problem on the pull request.
