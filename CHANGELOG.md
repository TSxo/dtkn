# Changelog

This file lists the changes in each version. All three crates share one version
number and follow [Semantic Versioning][semver]. Before 1.0.0, a minor version
may change the API.

## 0.1.0 (unreleased)

The first release:

- **`dtkn-cli`**: the `dtkn` command, which checks design tokens and turns them
  into code.
- **`dtkn`**: a library that reads design tokens in the DTCG 2025.10 format.
- **`dtkn-export`**: a library that writes them as CSS, Tailwind CSS v4,
  JavaScript, TypeScript, and JSON.

The [guide][guide] describes the command and the formats it reads and writes.

[guide]: https://tsxo.github.io/dtkn/
[semver]: https://semver.org/spec/v2.0.0.html
