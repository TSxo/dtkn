# Themes

A light and a dark theme, and what `dtkn init --themes` creates.

```text
tokens.resolver.json   combines the files below; light is the default
tokens/
├── palette.json       the raw colors, used by both themes
├── light.json         color.text, color.background, and so on
└── dark.json          the same names, with other colors
```

`dtkn build` writes three files, and a page loads all of them:

| File                                             | Holds                           | Applies when                                         |
| ------------------------------------------------ | ------------------------------- | ---------------------------------------------------- |
| [`build/tokens.css`](build/tokens.css)           | every token, in the light theme | always                                               |
| [`build/dark-system.css`](build/dark-system.css) | the dark theme's colors         | the system is set to dark and the page sets no theme |
| [`build/dark.css`](build/dark.css)               | the dark theme's colors         | the page sets `data-theme="dark"`                    |

```sh
dtkn check                                    # check both themes
dtkn list tokens.resolver.json -i theme=dark  # show the dark theme's tokens
dtkn build
```

The build fails if:

- a palette color refers to a theme color
- one theme is missing a color that the other has
- text is too hard to read in either theme

To add a theme, see
[Themes and modifiers](https://tsxo.github.io/dtkn/themes.html#add-another-theme)
in the guide.
