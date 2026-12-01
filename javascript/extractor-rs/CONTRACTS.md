# JavaScript extractor in Rust: contracts

Binding conventions for all work on the Rust port of the JavaScript/TypeScript extractor
(`javascript/extractor`, Java + Node). Change this file only together with the code it describes.

## Crates and dependency direction

| Crate (directory) | Package | Owns |
|---|---|---|
| `trap/` | `codeql-js-trap` | TRAP writing: labels, keys, escaping, tuples, file/folder preludes, locations, source archive, diagnostics, gzip/zstd output |
| `ast/` | `codeql-js-ast` | Arena + `NodeId` syntax model for JS/JSX/Flow/TS (`com.semmle.js.ast`, `.jsx`, `com.semmle.ts.ast`), and the parse result types every front end shares: `Position`, `SourceLocation`, `Token`, `Comment`, `ParseError`, `ParseResult` (`JSParser.Result`), `JavaString` and the literal token types; the JSON, JSDoc and regexp models in `ast/src/{json,jsdoc,regexp}`; the test-only AST dump (`DUMP_SCHEMA.md`) |
| `parser/` | `codeql-js-parser` | All parsers of `com.semmle.js.parser` and `com.semmle.jcorn`: the jcorn port with its dialect extensions, and the JSON, JSDoc, regexp and Angular-expression parsers in `parser/src/{json,jsdoc,regexp,angular}` |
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

`trap` and `ast` do not depend on each other; extraction code in `extractor` maps AST to TRAP. `ts` only
needs `ast` (its converter produces an `ast::ParseResult`), never `parser`. `main.rs` only parses
arguments and calls into the library. Each module in the table above belongs to the task that ports it;
touching another task's module needs the orchestrator's agreement.

## Behaviour

- Observable behaviour (TRAP/DB contents, diagnostics, source archive, exit codes, env/option
  handling, stdout lines tests rely on) equals the Java/Node extractor unless a deviation is approved.
- Don't add guarantees or validation the original does not have.

## AST model

- One `ast::Ast` arena per parsed text (a file or a script snippet); `NodeId`s are only meaningful within
  it, so maps from nodes to TRAP labels are per parse (or keyed by parse and node). A node referenced from
  two places is Java's shared node object; locations are shared through `LocId` like Java's mutable
  `SourceLocation` objects. Port each Java constructor call to the matching `Ast::make_*` factory where
  one exists, and reuse a `LocId` exactly where Java reuses a `SourceLocation` object.
- `Position` (Java's UTF-16 columns and offsets), `ParseError` and `JavaString` (Java string values,
  which may hold unpaired surrogates) are shared by all models. `SourceLocation` refers to an `Ast`'s
  text; models without an `Ast` (JSON, JSDoc, regexp) keep their own source representation, such as
  UTF-16 ranges of their input (a regexp term's source can be half a surrogate pair).
- Consumers port Java visitors to `ast::visitor::Visitor` (Java `super.visit(nd, c)` becomes the matching
  `super_*` function) or match on `NodeKind`.
- Visitors borrow the `Ast` immutably. The one change Java makes while visiting, `ASTExtractor`'s
  `addDefaultConstructor`, becomes a pass with `&mut Ast` before extraction that adds the synthetic
  constructor to every class whose `ClassBody::constructor()` is `None`. The result is the same: the
  only code that can read a class body before Java's visit of the class, `ScopeManager`'s declaration
  collector, ignores methods.
- Parser and converter changes are tested by comparing `ast::dump::to_json` with the Java dump
  (`ast/DUMP_SCHEMA.md`).

## Code

- tsrs trees (`P<…>` handles, `&'static str` texts) live in a per-file arena: use them only inside
  `codeql_js_ts::parse::with_source_file`, on a thread with `parse::PARSER_STACK_SIZE` of stack. The
  `'static` lifetimes are fake: anything that leaves the callback must be owned and refer to no tsrs
  data. Public functions of `codeql-js-ts` that see a tree return only owned results (e.g.
  `ast::ParseResult`, `String`), never tsrs types or `&'static str`s borrowed from the tree;
  reviewers check this for every change to `ts/`.
- No `unsafe`: every crate root (`lib.rs`, `main.rs`) has `#![forbid(unsafe_code)]`. Exceptions need
  explicit approval and are confined to a dedicated crate or module.
- Lints are the workspace lints in `ql/Cargo.toml` (`[lints] workspace = true`), checked with
  `-D warnings`; code is `rustfmt`-formatted.
- Errors: library code returns `Result` with a crate-local error type (an `enum`, or a struct with
  context); no `panic!`/`unwrap()` on input-dependent paths, except to port a Java
  `CatastrophicError`/`RuntimeException` that Java only catches per file; the panic message is the
  exception's `toString()`, e.g. `com.semmle.util.exception.CatastrophicError: <message>`. Only the
  driver decides whether an error is a per-file diagnostic, a user error or fatal, matching the Java
  exception handling it ports.
- Per-file failures: Java catches any `Throwable` while extracting a file, prints `Exception while
  extracting <file>.` with the stack trace, writes an internal-error diagnostic (`Internal error:
  <throwable>`) and exits immediately with status 1, abandoning the other files; `OutOfMemoryError`
  exits with 137 (`AutoBuild#extract`). The driver reproduces this: it runs each file under
  `catch_unwind` and maps a panic to the same output (`Internal error: <panic message>`) and exit. Rust
  cannot catch a native stack overflow, so recursive code (parsers, AST/scope/CFG extraction) must
  tolerate at least the deepest nesting Java handles with `-Xss16m` (deviation D5): it either iterates,
  or documents its per-level stack cost, which times Java's depth must fit in the driver's large,
  lazily committed worker stack. Recursion that is unbounded in the input has a fixed depth guard just
  above Java's depth that fails the file like Java's `StackOverflowError`. Tests cover nesting at Java's
  depth and beyond the guard. Memory exhaustion is the driver's concern (exit status 137), except for
  inputs whose cost in Java grows quadratically (deviation D6): code that would do the same quadratic
  work has a fixed guard just above what Java handles with its default heap, beyond which it fails
  the file with an error rendered as `java.lang.OutOfMemoryError: Java heap space`, which the driver
  maps to Java's out-of-memory exit.
- Stack budget: files are extracted on threads with `driver::runner::WORKER_STACK_SIZE` (1 GiB,
  reserved virtually and committed only as used; Java uses `-Xss16m`). Recursive components must fit
  their worst case at Java's depth into it, together with what they nest inside, and record it here:

  | Component | Stack per level (release) | Java's max depth (`-Xss16m`) | Guard | Worst case | Nests inside |
  |---|---|---|---|---|---|
  | TypeScript parser (tsrs, `ts::parse`; T1, T2) | ≤ ~1.8 KiB per estimate unit measured (`ts::parse::nesting_estimate` counts constructs tsrs parses recursively, and binary operators at 1/16 for its post-parse `import.meta` search); budget 8 KiB | Node ~22.7k (estimate) | `MAX_NESTING` = 131,072 | ≤ 1 GiB by construction (`PARSER_STACK_SIZE`) | TS file or HTML/Vue TS snippet, at the top of the file's extraction |
  | TypeScript converter (`ts::convert`) and tree walks (token rescan walk, the temporary wrapper JSON emitter; T2) | ≤ ~1.1 KiB per tree level measured (debug ~3.3 KiB) | Java (D1 reference) ~51.2k levels (comma sequences; `!` 45.6k, `+` 23k) | `ts::parse::MAX_DEPTH` = 60,000 | ~66 MiB (debug ~200 MiB) | after parsing, at the top of the file's extraction |
  | JSDoc type parser (`parser::jsdoc`) | 0.75–1.6 KiB (debug 4–6 KiB) | ~148.8k nested `(…)` | `MAX_TYPE_NESTING` = 150,000 | ~240 MiB (debug ~0.9 GiB) | JS extraction after the AST walk (Java `JSExtractor`), so shallow; JS may sit in an HTML `<script>` |
  | Regexp parser and extractor | iterative | ~77.8k groups | 90,000 groups / 180,000 v-flag classes | small | regexp literals during the JS AST walk |
  | JSON parser and extractor | iterative | ~35.3k arrays / ~33.1k objects | 36,000 | small | `.json` files |
  | YAML parser and extractor | iterative | ~87k | 87,000 | small | `.yml`/`.yaml` files, top level |
  | jcorn, AST, scope and CFG extraction | TBD (J1, X1, X2) | jcorn ~6,000 (JDUMP) | TBD | TBD | JS file or HTML `<script>`; regexps and literals nest inside |
  | HTML/Vue parser and DOM walk | TBD (M1, M2) | TBD | TBD | TBD | HTML files; scripts are extracted from within the walk |

  The largest single budget (the TypeScript parser's) sets the size; components that nest inside each
  other add up, so when the TBD rows are filled in, check that the deepest chain (HTML element
  nesting → `<script>` → JS AST → regexp/JSDoc) still fits.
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
