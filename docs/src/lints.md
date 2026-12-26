# Lint rules

A token file can be valid and still have a mistake in it, such as gray text on a
gray background. Lint rules look for these.

To try the default rules on a file:

```sh
dtkn check --lint tokens.json
```

To run them with every `dtkn build` and `dtkn check`, add a `[lint]` table to
`dtkn.toml`. [Configuration](configuration.md#lint) explains how to turn each
rule on or off, and which ones stop a build.

| Rule                                            | Finds                                                       | Default |
| ----------------------------------------------- | ----------------------------------------------------------- | ------- |
| [`deprecated-reference`](#deprecated-reference) | a reference to a deprecated token                           | warn    |
| [`hex-mismatch`](#hex-mismatch)                 | a hex code that doesn't match its color                     | warn    |
| [`empty-group`](#empty-group)                   | a group with nothing in it                                  | warn    |
| [`case-collision`](#case-collision)             | names that differ only in upper and lower case              | warn    |
| [`duplicate-key`](#duplicate-key)               | a key written twice                                         | warn    |
| [`incomplete-context`](#incomplete-context)     | a token that is missing from one theme                      | warn    |
| [`tier-order`](#tier-order)                     | a basic token that refers to a more specific one            | warn    |
| [`raw-value`](#raw-value)                       | a value written out where a reference is expected           | allow   |
| [`unused-token`](#unused-token)                 | a token that nothing refers to                              | allow   |
| [`low-contrast`](#low-contrast)                 | colors that are too similar to read                         | warn    |

`tier-order`, `raw-value`, and `unused-token` need [`tiers`](#tiers), and
`low-contrast` needs `pairs`. Without them, they find nothing.

## deprecated-reference

A token refers to one that is marked `$deprecated`. It still works, but the
deprecated token may be removed later. Deprecated tokens may refer to each
other.

```text
warning: tokens.json:15:15: color.link: refers to palette.navy, which is deprecated [deprecated-reference]
```

## hex-mismatch

A color can have a `hex` code for tools that don't support its color space. This
rule finds a code that gives a different color, which often happens when someone
changes the color and forgets the code. Colors inside borders, shadows, and
gradients are checked too.

```text
warning: tokens.json:4:75: palette.white: has the hex fallback #fffffe, but its components give #ffffff [hex-mismatch]
```

Outside sRGB, each channel may differ by one to allow for rounding. Colors that
a hex code can't represent are not checked.

For a `rec2020` color, the right hex code depends on
[how the color is converted](specification.md#token-files).

## empty-group

A group has no tokens or groups in it. It may be left over from moving tokens,
or it may be a token that is missing its `$value`.

```text
warning: tokens.json:17:5: color.status: has no tokens or groups [empty-group]
```

## case-collision

Two names in the same group differ only in upper and lower case. This is valid,
but tools that change the case of names can't tell them apart.

```text
warning: tokens.json:14:5: color.Text: differs only in case from color.text, so tools that change the case of names cannot tell them apart [case-collision]
```

## duplicate-key

A key is written twice in the same object. Only the last one is used.

```text
warning: tokens.json:19:14: space: $type is written again later; only the last is kept, so this one is dropped [duplicate-key]
```

## incomplete-context

In a [resolver document](themes.md), one theme has a token that another doesn't.
Anything that uses the token fails in the theme that lacks it.

```text
warning: tokens/light.json:5:5: color.border: is defined in the light context of theme but not in dark [incomplete-context]
```

This applies to every modifier, not only themes. dtkn doesn't report a token
that every combination gets from somewhere else, such as a set.

## Tiers

The next three rules are for design systems built in layers. For example, the
project from `dtkn init --themes` has two: `palette` holds raw colors, and
`color` gives them a purpose. List the layers in `dtkn.toml`, starting with the
most basic:

```toml
[lint]
tiers = ["palette", "color"]
```

Tokens that are in none of the tiers are not checked by these rules.

## tier-order

A token refers to one in a later tier. Here, a palette color depends on
`color.link`, when it should be the other way around:

```text
warning: tokens.json:8:16: palette.focus: is in the palette tier but refers to color.link, in the later color tier [tier-order]
```

A token may refer to others in its own tier.

## raw-value

A token after the first tier has a value written out, instead of a reference.
Here, `color.overlay` has its own color when the others use the palette:

```text
warning: tokens.json:16:18: color.overlay: is in the color tier but holds a value of its own, not a reference to a token [raw-value]
```

A value made of several parts, such as a border, is fine if at least one part is
a reference.

This rule is off by default, because many systems have a few raw values on
purpose. When you turn it on, list those under `exclude`:

```toml
[lint.rules.raw-value]
level = "warn"
exclude = ["color.overlay"]
```

## unused-token

No other token refers to this one. The last tier is not checked, because those
tokens are used by your product, which dtkn can't see.

```text
warning: tokens.json:5:5: palette.black: is not referred to by any token [unused-token]
```

This rule is off by default. Before you delete a token it reports, make sure
your product doesn't use it directly.

If you have several modifiers, dtkn checks each context with the other modifiers
at their defaults. It may report a token that is used only when two of them are
changed together.

## low-contrast

Text is too close in color to its background. The limits come from the Web
Content Accessibility Guidelines (WCAG) 2.2. You list the pairs of colors to
check:

```toml
[lint.rules.low-contrast]
level = "deny"
pairs = [
  { foreground = "color.text", background = "color.background" },
  { foreground = "color.heading", background = "color.background", large = true },
]
```

```text
tokens.json:10:15: color.text: has a contrast ratio of 1.86:1 against color.background, less than the 4.5:1 that WCAG 2.2 AA requires [low-contrast]
```

Set `large = true` for large text, which needs less contrast. WCAG counts text
as large from 18 point (24 CSS pixels), or 14 point if it is bold (about 18.7
CSS pixels).

For stricter limits, add `wcag = "AAA"`:

| Level             | Normal text | Large text |
| ----------------- | ----------- | ---------- |
| `AA`, the default | 4.5:1       | 3:1        |
| `AAA`             | 7:1         | 4.5:1      |

Some details:

- In a resolver document, every pair is checked in every combination of themes
  and other modifiers.
- A pair must name tokens, not groups. If a group has a `$root` token, name it
  in full, such as `color.text.$root`.
- If the foreground is partly transparent, dtkn blends it with the background
  first. If the background is partly transparent, dtkn can't tell what is behind
  it, and reports the pair.
- Ratios are rounded down, so 4.499:1 is shown as 4.49:1 and fails.
- Chrome shows `rec2020` colors lighter than dtkn expects. See
  [Reading the specification](specification.md#token-files).
