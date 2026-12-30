# Changelog

This file lists the changes in each version. All three crates share one version
number and follow [Semantic Versioning][semver]. Before 1.0.0, a minor version
may change the API.

## 0.1.2 (2026-12-31)

Changes:

- In a resolver document, sources can refer to sets at most 1,000 times in one
  combination. Before, sets that each referred to another one twice could make
  dtkn load the same files a huge number of times.

Fixes:

- Pointers can be percent-encoded, so `#/brand%20x/$value` finds a token named
  `brand x`. Writing the space still works.

## 0.1.1 (2026-12-27)

Changes:

- `$extends` and references together can copy at most 500,000 values and 32 MB
  of text in one document. Before, `$extends` could copy a million members, and
  references had no limit, so a small file could use over 1 GB of memory. What
  is written in the file doesn't count.

Fixes:

- With `light-dark()`, two colors could refer to each other if one theme pointed
  one way and the other theme pointed back. Browsers ignored both. dtkn now
  writes a value in place of one of the references.
- `dtkn build` and `dtkn export` could replace a token file if its path was
  written through a missing directory, if only an unused modifier named it, or
  through a hard link. Hard links are not checked on Windows.
- Two outputs could write to the same file if one path was relative and the
  other absolute, or if they were links to each other.
- `Resolver::files` left out the files of modifiers that `resolutionOrder`
  doesn't use.
- The lint rules missed references in a dash pattern inside a border.
- A token file with a token named `resolutionOrder` was read as a resolver
  document.
- Tokens named `__proto__` were lost in JavaScript and TypeScript.
- A line break in a font or token name gave invalid CSS.

## 0.1.0 (2026-12-27)

The first release:

- **`dtkn-cli`**: the `dtkn` command, which checks design tokens and turns them
  into code.
- **`dtkn`**: a library that reads design tokens in the DTCG 2025.10 format.
- **`dtkn-export`**: a library that writes them as CSS, Tailwind CSS v4,
  JavaScript, TypeScript, and JSON.

The [guide][guide] describes the command and the formats it reads and writes.

[guide]: https://tsxo.github.io/dtkn/
[semver]: https://semver.org/spec/v2.0.0.html
