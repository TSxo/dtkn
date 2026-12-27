# Commands

| Command                            | What it does                                             |
| ---------------------------------- | -------------------------------------------------------- |
| [`dtkn init`](#init)               | creates a project, or a `dtkn.toml` for tokens you have  |
| [`dtkn check`](#check)             | finds problems                                           |
| [`dtkn build`](#build)             | writes every output in `dtkn.toml`                       |
| [`dtkn list`](#list)               | shows every token and its value                          |
| [`dtkn export`](#export)           | writes one format, without a `dtkn.toml`                 |
| [`dtkn resolve`](#resolve)         | prints the tokens as DTCG, with references replaced      |
| [`dtkn migrate`](#migrate)         | converts a file written for an earlier draft             |
| [`dtkn completions`](#completions) | sets up tab completion in your shell                     |

`dtkn build` always reads `dtkn.toml`. `dtkn check` reads it when you don't name
a file. The commands that take a `FILE` accept a token file or a
[resolver document](themes.md), except `dtkn migrate`, which takes token files
only.

Run `dtkn help COMMAND` for the full list of options.

## init

```sh
dtkn init [DIR]
```

Creates a `dtkn.toml` and a token file in `DIR`, or in the current directory.

| Option             | What it does                                                               |
| ------------------ | -------------------------------------------------------------------------- |
| `--format FORMATS` | the outputs to set up, such as `css,tailwind`; `css` by default            |
| `--themes`         | creates a light and a dark theme                                           |
| `--source PATH`    | uses a token file or resolver document you have, and creates no token file |
| `--resolver`       | also creates a resolver document, so that you can add themes later         |

`--themes` can't be combined with `--source` or `--resolver`.

`dtkn init` never overwrites a file. If a file it needs to create exists, or one
can't be written, it leaves the directory as it was.

## check

```sh
dtkn check [FILE...]
```

Finds problems, and shows the file, line, and column of each:

```console
$ dtkn check tokens.json
tokens.json:10:15: color.text: refers to palette.grey.900, which is not a token
1 of 1 documents have problems
```

For a resolver document, it checks every combination of contexts.

It checks all your tokens, and shows the first problem of each one. Fixing that
can reveal others. For example, if a token has an invalid name, dtkn reports
that first, and checks references and values once the name is fixed.

Without a file, `dtkn check` reads `dtkn.toml`, checks the `source` it names,
and runs the lint rules it sets.
**If you name a file, `dtkn.toml` is not used.** To use its lint rules and its
`upgrade` setting, add `--config dtkn.toml`.

| Option            | What it does                                                          |
| ----------------- | --------------------------------------------------------------------- |
| `--config PATH`   | uses this configuration instead of `dtkn.toml`                        |
| `--lint`          | runs the lint rules that are on by default                            |
| `--warn RULE`     | reports what a rule finds as a warning                                |
| `--deny RULE`     | reports what a rule finds as an error, which fails the check          |
| `--allow RULE`    | turns a rule off                                                      |
| `--deny-warnings` | runs the lint rules, and fails on warnings too                        |
| `--upgrade`       | accepts values from [earlier drafts](earlier-drafts.md)               |
| `--format FORMAT` | how to print problems: `text` (the default), `json`, or `github`      |

`--warn`, `--deny`, and `--allow` also turn linting on, and override the levels
in `dtkn.toml`. Repeat them to set several rules. If you set one rule twice, the
last one counts. [Lint rules](lints.md) describes each rule.

### Output for other tools

`--format github` prints GitHub Actions commands, which mark each problem on the
pull request.

`--format json` prints a list with one object for each problem:

```json
[
  {
    "severity": "error",
    "file": "tokens.json",
    "line": 10,
    "column": 15,
    "path": "color.text",
    "code": null,
    "inputs": null,
    "message": "refers to palette.grey.900, which is not a token"
  }
]
```

`code` is the name of the lint rule, if one found the problem. It is
`earlier-draft` for a value that `--upgrade` converted. `inputs` is the
combination of contexts, if the problem appears only in some.

## build

```sh
dtkn build
```

Writes every output in `dtkn.toml`. It writes nothing if:

- the tokens have errors
- a lint rule set to `deny` finds something
- one of the outputs can't hold its tokens, such as when two of them would get
  the same CSS name
- an output would replace `dtkn.toml`, or a file that your tokens are in

If a file can't be written, for example because the disk is full, the outputs
before it are already up to date.

| Option          | What it does                                                         |
| --------------- | -------------------------------------------------------------------- |
| `--config PATH` | uses this configuration instead of `dtkn.toml`                       |
| `--check`       | writes nothing, and fails if an output is missing or out of date     |

## list

```sh
dtkn list FILE
```

Shows each token's path, type, and value. If the value is a reference, it also
shows the token it comes from:

```console
$ dtkn list tokens.resolver.json -i theme=dark
palette.white     color  {"colorSpace":"srgb","components":[1,1,1],"hex":"#ffffff"}
…
color.background  color  {"colorSpace":"oklch","components":[0.13,0.02,265]}  from {palette.gray.950}
color.surface     color  {"colorSpace":"oklch","components":[0.21,0.02,265]}  from {palette.gray.900}
…
```

| Option                       | What it does                                            |
| ---------------------------- | ------------------------------------------------------- |
| `--input NAME=CONTEXT`, `-i` | chooses a context, such as `theme=dark`                 |
| `--upgrade`                  | accepts values from [earlier drafts](earlier-drafts.md) |

## export

```sh
dtkn export FILE --format FORMAT
```

Prints the tokens in one format. Use it to try a format, or in a script that
doesn't need a `dtkn.toml`. The formats are `css`, `tailwind`, `js`, `ts`,
`json`, and `dtcg`; see [Output formats](formats.md).

| Option                        | What it does                                                   |
| ----------------------------- | -------------------------------------------------------------- |
| `--output PATH`, `-o`         | writes to a file instead of the terminal                       |
| `--input NAME=CONTEXT`, `-i`  | chooses a context, such as `theme=dark`                        |
| `--include PATTERN`           | writes only these tokens; repeat for more                      |
| `--exclude PATTERN`           | leaves these tokens out; repeat for more                       |
| `--selector SELECTOR`         | for CSS, the selector to use; `:root` by default               |
| `--media QUERY`               | for CSS, a media query to put the rule in                      |
| `--prefix NAME`               | for CSS, a prefix for every property name, such as `ds`        |
| `--namespace NAMESPACE=GROUP` | for Tailwind, connects a group to a namespace; repeat for more |
| `--upgrade`                   | accepts values from [earlier drafts](earlier-drafts.md)        |

`--output` can't replace a file that the tokens are read from.

For example, this prints the dark theme's colors:

```sh
dtkn export tokens.resolver.json --format css -i theme=dark --include color --selector "[data-theme=dark]"
```

[Patterns](configuration.md#patterns) explains what `--include` and `--exclude`
accept.

## resolve

```sh
dtkn resolve FILE
```

Prints a DTCG document in which every reference is replaced with its value, and
every token has its own type. Use it for tools that can't follow references. It
takes `--input` and `--upgrade`, as `dtkn list` does.

## migrate

```sh
dtkn migrate FILE
```

Converts a token file written before DTCG 2025.10, and prints the result.

| Option                | What it does                               |
| --------------------- | ------------------------------------------ |
| `--write`             | changes `FILE` itself                      |
| `--output PATH`, `-o` | saves the result to another file           |

See [Earlier drafts](earlier-drafts.md).

## completions

```sh
dtkn completions SHELL
```

Prints a script that lets your shell complete dtkn's commands and options when
you press Tab. Add the line for your shell to its startup file:

| Shell        | File          | Line                                                             |
| ------------ | ------------- | ---------------------------------------------------------------- |
| `bash`       | `~/.bashrc`   | `eval "$(dtkn completions bash)"`                                |
| `zsh`        | `~/.zshrc`    | `source <(dtkn completions zsh)`                                 |
| `fish`       | `config.fish` | `dtkn completions fish \| source`                                |
| `powershell` | `$PROFILE`    | `dtkn completions powershell \| Out-String \| Invoke-Expression` |

`elvish` is supported too.

In `zsh`, completions have to be turned on first. If you see
`command not found: compdef`, put this line before the one above. A new Mac
needs it:

```sh
autoload -Uz compinit && compinit
```

## Exit codes

| Code | Meaning                                                                                                                                |
| ---- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `0`  | Everything worked. There may be warnings.                                                                                              |
| `1`  | The tokens have problems, an input such as `theme=dark` matches nothing, an output is out of date, or a file can't be read or written. |
| `2`  | The command or `dtkn.toml` has a mistake, such as an unknown option or setting.                                                        |
