# Tailwind

A theme for Tailwind CSS v4. [`dtkn.toml`](dtkn.toml) says which group of
[`tokens.json`](tokens.json) goes in each of Tailwind's namespaces:

| Namespace | Group    | Gives you classes such as       |
| --------- | -------- | ------------------------------- |
| `color`   | `color`  | `bg-brand-500`, `text-gray-900` |
| `spacing` | `space`  | `p-gutter`, `gap-section`       |
| `radius`  | `radius` | `rounded-card`, `rounded-pill`  |
| `font`    | `font`   | `font-sans`, `font-display`     |
| `text`    | `type`   | `text-body`, `text-headline`    |

`dtkn build` writes [`build/theme.css`](build/theme.css), and
[`app.css`](app.css) imports it after Tailwind.

The text classes set the size, line height, weight, and letter spacing together.

If a token doesn't fit its namespace, such as a color in `spacing`, dtkn reports
it and writes nothing.
