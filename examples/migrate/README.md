# Migrate

[`tokens.json`](tokens.json) is written for a draft before DTCG 2025.10. Its
colors are hex strings, and its sizes and durations are strings such as `"16px"`
and `"200ms"`.

[`dtkn.toml`](dtkn.toml) sets `upgrade = true`, so dtkn accepts these values as
they are:

```sh
dtkn check   # notes each older value
dtkn build   # writes build/tokens.css
```

To convert the file instead:

```sh
dtkn migrate tokens.json           # print the converted file
dtkn migrate tokens.json --write   # change the file itself
```

After that, you can remove `upgrade = true`.
