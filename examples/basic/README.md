# Basic

The smallest project, and what `dtkn init` creates.

- [`tokens.json`](tokens.json) holds colors, spacing, a corner radius, fonts,
  and a duration. `palette` has the raw colors, and `color` says what each one
  is for.
- [`dtkn.toml`](dtkn.toml) says to write them as CSS.
- [`build/tokens.css`](build/tokens.css) is the result.

```sh
dtkn check   # look for problems
dtkn build   # write build/tokens.css
```

`dtkn.toml` also checks that the text color is readable on the background. If
you make it too light, `dtkn build` reports it and writes nothing.

To start with more outputs, use `dtkn init --format css,tailwind,ts`.
