# JavaScript analysis support for CodeQL

This directory contains the JavaScript extractor and the CodeQL libraries and queries used to
analyze JavaScript and TypeScript code.

## Extractor dependency notices

The generated [NOTICES](NOTICES) lists production dependencies shipped with the extractor. It
contains metadata and references only; legal texts are shared in the CLI distribution's
`Open-Source-Notices` directory.

When changing the TypeScript parser wrapper's dependencies, regenerate and check the file:

```sh
bazel run //javascript:generate-notices -- --write
bazel test //javascript:generate_notices_test
```

The generator follows production dependencies from the parser wrapper's `package.json` and locked
versions from its `package-lock.json`. Unknown dependencies require reviewed attribution metadata
in `javascript/generate_notices.py`. The production package build validates that referenced legal
texts exist in the CLI's shared directory.
