# JavaScript extractor in Rust: contracts

Binding conventions for all work on the Rust port of the JavaScript/TypeScript extractor
(`javascript/extractor`, Java + Node). Change this file only together with the code it describes.

## Crates and dependency direction

| Crate (directory) | Package | Owns |
|---|---|---|
| `trap/` | `codeql-js-trap` | TRAP writing: labels, keys, escaping, tuples, file/folder preludes, locations, source archive, diagnostics, gzip/zstd output |
| `ast/` | `codeql-js-ast` | Arena + `NodeId` syntax model for JS/JSX/Flow/TS, JSDoc, regexp and JSON |
| `parser/` | `codeql-js-parser` | JavaScript parser (jcorn port) and its dialect extensions |
| `ts/` | `codeql-js-ts` | TypeScript parser adapter and `TypeScriptASTConverter` port |
| `extractor/` | `codeql-js-extractor` | Library: `extract::{ast,scope,cfg,lexical,jsdoc,regexp}`, `markup::{html,vue,angular,xml}`, `data::{json,yaml}`, `driver::{autobuild,main,trapcache,overlay,config}`, `ts_wrapper` (temporary TypeScript parser process of the Java extractor); thin binary `codeql-extractor-javascript` (`src/main.rs`) |

Allowed dependencies (no others, no cycles):

```
trap   <- (none)
ast    <- (none)
parser <- ast
ts     <- ast
extractor <- trap, ast, parser, ts
```

`trap` and `ast` do not depend on each other; extraction code in `extractor` maps AST to TRAP. `main.rs`
only parses arguments and calls into the library. Each module in the table above belongs to the
task that ports it; touching another task's module needs the orchestrator's agreement.

## Behaviour

- Observable behaviour (TRAP/DB contents, diagnostics, source archive, exit codes, env/option
  handling, stdout lines tests rely on) equals the Java/Node extractor unless a deviation is approved.
- Don't add guarantees or validation the original does not have.

## Code

- tsrs trees (`P<…>` handles, `&'static str` texts) live in a per-file arena: use them only inside
  `codeql_js_ts::parse::with_source_file`, on a thread with `parse::PARSER_STACK_SIZE` of stack.
- No `unsafe`: every crate root (`lib.rs`, `main.rs`) has `#![forbid(unsafe_code)]`. Exceptions need
  explicit approval and are confined to a dedicated crate or module.
- Lints are the workspace lints in `ql/Cargo.toml` (`[lints] workspace = true`), checked with
  `-D warnings`; code is `rustfmt`-formatted.
- Errors: library code returns `Result` with a crate-local error type (an `enum`, or a struct with
  context); no `panic!`/`unwrap()` on input-dependent paths. Only the driver decides whether an error
  is a per-file diagnostic, a user error or fatal, matching the Java exception handling it ports.
- Logging: no direct `println!`/`eprintln!` in library code except output the original prints (e.g.
  `Extracting …` lines); return that through the driver.
- Ported code carries a comment naming the original symbol, e.g.
  `// Port of com.semmle.js.extractor.ASTExtractor#visit(Literal)`, or for TypeScript sources
  `// Port of javascript/extractor/lib/typescript/src/main.ts#handlePrepareFilesCommand`. Code duplicated from
  another language's extractor references that path/symbol the same way.

## Tests

- Unit tests live next to the code (`#[cfg(test)] mod tests`). Golden/fixture tests live in
  `<crate>/tests/*.rs` with data under `<crate>/tests/<suite>/`; reuse the Java extractor's
  goldens in `javascript/extractor/tests/` in place instead of copying them.
- Tests are hermetic: no network, no Java/Node, temporary files only under the test's own temp dir.
- Run from `ql/`:

  ```
  P="-p codeql-js-trap -p codeql-js-ast -p codeql-js-parser -p codeql-js-ts -p codeql-js-extractor"
  cargo fmt $P --check
  cargo clippy $P --all-targets -- -D warnings
  cargo test $P
  bazel build //javascript/extractor-rs/...
  ```

  and, for packaging changes, `./build target/intree/codeql-javascript` from the semmle-code root,
  which ships the binary as `javascript/tools/{CODEQL_PLATFORM}/extractor`.

## Dependencies

- Third-party crates are added only by dedicated deps tasks, never by implementers. Request one from
  the orchestrator with name, version, licence and why the standard library or an existing workspace
  crate does not suffice. Prefer crates already in `ql/Cargo.lock`.
- Only permissive licences (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode). After changing a
  `Cargo.toml`, run `misc/bazel/3rdparty/update_rust_workspace_deps.sh` (needs `bazel` on `PATH`)
  and commit `Cargo.lock`, `MODULE.bazel` and `misc/bazel/3rdparty/rust_workspace_deps/` together.
- Not-yet-used dependencies are kept alive with `use <crate> as _;` in the crate root; remove the
  line when the dependency is first used.

## Licence attribution

Code derived from third-party sources (e.g. SnakeYAML, Apache-2.0) gets a header comment naming the
original project, file and licence, and an entry in a `NOTICE` file in the root of the crate that
contains it (project, version/commit, licence, copyright, derived files). Code under
non-permissive licences (e.g. Jericho HTML, EPL/LGPL) must not be read or ported; reimplement its
observable behaviour clean-room.
