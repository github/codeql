# Agent instructions

This is a CodeQL extractor that maps a language's parse tree onto a shared AST
using the `yeast` desugaring engine. Swift and Kotlin use native Rust parsers.

## Building
- To build the extractor, run `scripts/create-extractor-pack.sh`

## Swift Parser
- The `swift-parser` crate exposes a generic `SyntaxSink` API.
  `extractor/src/languages/swift/parse.rs` builds a `yeast::Ast` directly from
  parser callbacks, without JSON or an intermediate syntax tree. The grammar
  lives in `swift-parser/src/parser`.
- Build with `cargo build -p codeql-extractor-unified` from the repository root.
  Cargo and Bazel always use the native parser; neither needs a Swift toolchain.
- Fixtures and corpus projects compare the native syntax tree and trivia with
  Apple's SwiftSyntax. The optional oracle is a pure Swift executable under
  `swift-parser/oracle`, built lazily by the test runner when reference JSON
  must be generated or checked. Its JSON adapter lives only in
  `swift-parser/test-runner/reference_adapter.rs`.

- The raw parse tree's shape is described by `extractor/swift_node_types.yml`,
  which is generated from swift-syntax by `swift-parser/oracle/schemagen`. Do not
  edit it by hand; regenerate it with `scripts/regenerate-node-types.sh` after
  changing the pinned swift-syntax version, then review the diff alongside the
  mapping in `extractor/src/languages/swift/swift.rs`.

## Kotlin Parser
- `kotlin-parser` targets JetBrains' Kotlin LightTree. The extractor selects file
  grammar for `.kt` and script grammar for `.kts`; no JDK is needed for either.
- Run `cargo test -p kotlin-parser` for offline parser fixtures. The pinned JVM
  oracle under `kotlin-parser/oracle` is for regenerating reference trees and
  differential testing, not production extraction. See
  `kotlin-parser/test-runner/README.md` for the live comparison and benchmark.
  Keep the upstream license and notice with the extractor pack.

## AST Mapping
- The target AST shape is described by `extractor/ast_types.yml`.

- The Swift mapping is in `extractor/src/languages/swift/swift.rs`; the Kotlin
  mapping is in `extractor/src/languages/kotlin/`.

- To run tests for the parser and mapping, run `cargo test` in the `extractor`
  directory. These tests do not require Swift. The tests can also be run under
  Bazel via `bazel test //unified/extractor:all_tests`.

- Extractor test cases are located under `extractor/tests/corpus/{swift,kotlin}`.

- Each test case has a corresponding `.output` file containing its generated output along with a copy of the test case itself.

- Check the output files for correctness but do not edit them manually. Regenerate them with `scripts/update-corpus.sh`, or just Kotlin with `scripts/update-corpus.sh kotlin_corpus`.

## CodeQL Testing
- If you changed the extractor code or Unified QL tests report an incompatible database schema, rebuild with `scripts/create-extractor-pack.sh` and rerun the tests with `--search-path extractor-pack`.

- To run all CodeQL tests, run `codeql test run --search-path extractor-pack ql/test`

- To update the expected output, pass `--learn` to the `codeql test run` command.

- To run a specific test, pass the specific directory to the `codeql test run` command instead of `ql/test`.
