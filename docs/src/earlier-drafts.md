# Earlier drafts

Before version 2025.10, the DTCG format wrote some values as strings: colors as
`"#0066ff"`, sizes as `"16px"`, and durations as `"200ms"`. Version 2025.10
writes them as objects, so dtkn reports the old form as an error.

If your files use the old form, you can convert them once, or have dtkn read
them as they are.

## Convert your files

`dtkn migrate` rewrites a token file in the new form. Add `--write` to change
the file itself:

```console
$ dtkn migrate tokens.json --write
tokens.json:4:16: palette.white: rewrote "#fff" from an earlier draft
tokens.json:5:24: palette.gray.900: rewrote "#1a1d23" from an earlier draft
…
wrote tokens.json with 17 changes
```

For example, `"16px"` becomes `{ "value": 16, "unit": "px" }`. A hex color
becomes an sRGB color, and keeps the hex code as a fallback.

To see the result without changing your file, leave out `--write`. dtkn prints
the new document, or saves it to the file you name with `--output`.

Some things to know:

- If the converted file still has problems, dtkn lists them.
- dtkn converts a value only if its token, or a group around it, has a `$type`.
  A type that comes from a reference or `$extends` is not enough.
- If a key is written twice in one object, only the last is kept, as in any JSON
  reader. dtkn warns you about each one it drops.
- `dtkn migrate` takes token files, not resolver documents. Convert each token
  file that your resolver document names.

## Read old files without converting them

If you can't convert the files yet, set `upgrade` in `dtkn.toml`:

```toml
source = "tokens.json"
upgrade = true
```

`dtkn build` and `dtkn check` then accept the old values. `dtkn check` prints a
note for each one:

```console
$ dtkn check
note: tokens.json:4:16: palette.white: rewrote "#fff" from an earlier draft [earlier-draft]
note: tokens.json:5:24: palette.gray.900: rewrote "#1a1d23" from an earlier draft [earlier-draft]
…
ok: tokens.json
```

Your files don't change. Once you have converted them, remove `upgrade = true`.

When you give a file on the command line, use `--upgrade` instead. `dtkn check`,
`dtkn list`, `dtkn resolve`, and `dtkn export` take it:

```sh
dtkn list tokens.json --upgrade
```

The [`migrate` example](https://github.com/TSxo/dtkn/tree/HEAD/examples/migrate)
has a file to practice on.
