# Go analysis support for CodeQL

This sub-folder contains the extractor, CodeQL libraries, and queries that power Go
support for CodeQL.

It contains two major components:
  - an extractor, itself written in Go, that parses Go source code and converts it into a database
    that can be queried using CodeQL.
  - static analysis libraries and queries written in [CodeQL](https://codeql.github.com/docs/) that can be
    used to analyze such a database to find coding mistakes or security vulnerabilities.

## Usage

To analyze a Go codebase, either use the [CodeQL command-line
interface](https://codeql.github.com/docs/codeql-cli/) to create a database yourself, or
download a pre-built database from [GitHub.com](https://docs.github.com/en/code-security/codeql-cli/using-the-codeql-cli/creating-codeql-databases#downloading-databases-from-githubcom). You can then run any of the
queries contained in this repository either on the command line or using the VS Code extension.

## Contributions

Contributions are welcome! Please see our [contribution guidelines](CONTRIBUTING.md) and our
[code of conduct](CODE_OF_CONDUCT.md) for details on how to participate in our community.

## Licensing

The code in this repository is licensed under the [MIT license](LICENSE).

### Extractor dependency notices

The generated [NOTICES](NOTICES) lists the third-party components shipped with the
extractor. It contains only metadata and references: legal texts are shared in the
CLI distribution's `Open-Source-Notices` directory, not copied into this repository.
Extractor-only archives rely on that directory from the CLI.

When adding or updating dependencies, run from this repository's root:

```sh
bazel run //go:generate-notices -- --write
bazel build //go:checked-notices
```

Commit `go/NOTICES` with the dependency change. For a new dependency, review its
licensing and add reference-only metadata to `CATALOG` in
`go/generate_notices.py`. Reuse existing legal-file references wherever they cover
the dependency's requirements. This common path needs no corresponding change
to the shared legal-text inventory. A new required license, copyright statement,
or supplementary notice that is not already covered must be manually added to
that inventory before a CLI bundle can ship.

Discovery follows the shipped Go binaries across all supported platforms, including
both macOS architectures, and accounts for the tokenizer's copied Java sources.
Test-only dependencies and compile-only Java API stubs are excluded. The normal
packaging path checks that NOTICES is current. The public check needs no private
files; CLI bundle packaging separately requires every referenced legal file to
exist and be nonempty. To also check references while regenerating, supply
`--legal-dir=/path/to/Open-Source-Notices`.

## Resources

- [Writing CodeQL queries](https://codeql.github.com/docs/writing-codeql-queries/codeql-queries/)
- [Learning CodeQL](https://codeql.github.com/docs/writing-codeql-queries/ql-tutorials/)
