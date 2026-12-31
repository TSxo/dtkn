# Reading the specification

dtkn follows the DTCG 2025.10 [Format], [Color], and [Resolver] specifications,
and passes the community group's full conformance suite.

In some places the specification contradicts itself, leaves something out, or
lets each tool decide. This page lists what dtkn does in those places. You don't
need it for everyday use, but it can help if another tool reads your files
differently.

[Format]: https://www.designtokens.org/tr/2025.10/format/
[Color]: https://www.designtokens.org/tr/2025.10/color/
[Resolver]: https://www.designtokens.org/tr/2025.10/resolver/

## Token files

**A reference in a list must give one item.** Shadows, gradients, and dash
patterns can be lists, and an item can refer to another token. If that token is
itself a list of two or more, such as a shadow with two layers, dtkn reports an
error. The specification says that lists are not merged, and that each item must
be a single shadow or stop.

**A `$ref` to a token's value ends in `/$value`.** Write
`"$ref": "#/colors/blue/$value"`, not `"#/colors/blue"`. One table and one
example in the specification show the shorter form, but its text and the
conformance suite use the longer one. The error message tells you to add
`/$value`.

**A `$ref` inside a value has nothing beside it.** The specification doesn't say
what other keys there would mean, so
`{ "$ref": "#/colors/blue/$value", "alpha": 0.5 }` is an error.

**A `$ref` can be percent-encoded after the `#`.** `#/brand%20x/$value` and
`#/brand x/$value` both find a token named `brand x`. The name of a file, before
the `#`, is used as you write it.

**An extending group's `$type` applies to the tokens it inherits.** If a group
uses `$extends` and has its own `$type`, inherited tokens without a type get
that one. If a token's value doesn't fit the type, dtkn reports an error.

**`$extends` copies everything the other group has**, including what that group
inherits. If `card` extends `panel`, then a group that extends `card.header`
also gets the tokens of `panel.header`.

**A list of fonts can't contain a reference such as `"{font.body}"`.** The
specification allows only names in the list. To use a name from another token,
write `{ "$ref": "#/font/body/$value" }`.

**Some lists can't be empty.** The conformance suite rejects empty gradients and
dash patterns. dtkn also rejects empty shadows, font families, and font names,
which the specification doesn't mention.

**Gradient positions can be outside 0 to 1.** CSS output limits them to that
range, as the specification says. The other formats keep the number you wrote.

**A group can have a `$type` and nothing else.** This is valid, but the
[`empty-group`](lints.md#empty-group) rule warns about it, because it is
probably a token without a `$value`.

**`rec2020` colors can look different in a browser.** dtkn converts them as the
current CSS Color 4 does, with a gamma of 2.4. Chrome still uses an older curve,
which makes mid-tones lighter. For example, the gray
`color(rec2020 0.49 0.49 0.49)` has a contrast of 4.56:1 on white in dtkn, but
about 3.5:1 in Chrome. This affects the [`low-contrast`](lints.md#low-contrast)
and [`hex-mismatch`](lints.md#hex-mismatch) rules. CSS output isn't affected,
because it keeps the color as you wrote it.

**There is a limit on how much can be copied.** `$extends` and references copy
what they name, so a small file can describe a huge one. dtkn stops with an
error if they copy more than 500,000 values, or 32 MB of text. What you write in
the file doesn't count, and real design systems stay far below this.

## Resolver documents

**A set and a modifier can have the same name** if they are defined under `sets`
and `modifiers`. One written directly in `resolutionOrder` needs a name that
nothing else there uses. You can't list the same set or modifier twice.

**A modifier needs at least two contexts.** The specification says that tools
must reject none and should reject one. dtkn rejects both.

**Upper and lower case usually don't matter in inputs.** `-i Theme=DARK` chooses
`dark`. If two names differ only in case, you have to write the one you want
exactly. You can choose only one context for each modifier.

**References can point to other files on your computer, but not to URLs.** You
can also refer to part of a file, such as `base.json#/color`. The part after `#`
must start with `/`.

**`$defs` can hold tokens for sources to use**, such as
`{ "$ref": "#/$defs/brand" }`. The specification leaves the use of `$defs` to
each tool.

**There is a limit on how often sets are used.** In one combination of contexts,
sources can refer to sets at most 1,000 times. The sets in `resolutionOrder`
don't count.

**Comments are not supported.** The specification allows resolver documents to
be written in JSONC or JSON5, but dtkn reads only JSON.
