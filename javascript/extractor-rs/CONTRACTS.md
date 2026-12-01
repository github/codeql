# JavaScript extractor in Rust: contracts

Binding conventions for all work on the Rust port of the JavaScript/TypeScript extractor
(`javascript/extractor`, Java + Node). Change this file only together with the code it describes.

## Crates and dependency direction

| Crate (directory) | Package | Owns |
|---|---|---|
| `trap/` | `codeql-js-trap` | TRAP writing: labels, keys, escaping, tuples, file/folder preludes, locations, source archive, diagnostics, gzip/zstd output |
| `ast/` | `codeql-js-ast` | Arena + `NodeId` syntax model for JS/JSX/Flow/TS (`com.semmle.js.ast`, `.jsx`, `com.semmle.ts.ast`), and the parse result types every front end shares: `Position`, `SourceLocation`, `Token`, `Comment`, `ParseError`, `ParseResult` (`JSParser.Result`), `JavaString` and the literal token types; the JSON, JSDoc and regexp models in `ast/src/{json,jsdoc,regexp}`; the test-only AST dump (`DUMP_SCHEMA.md`) |
| `parser/` | `codeql-js-parser` | All parsers of `com.semmle.js.parser` and `com.semmle.jcorn`: the jcorn port with its dialect extensions and the Angular-expression parser in `parser/src/jcorn`, and the JSON, JSDoc and regexp parsers in `parser/src/{json,jsdoc,regexp}` |
| `ts/` | `codeql-js-ts` | TypeScript parser adapter and `TypeScriptASTConverter` port |
| `extractor/` | `codeql-js-extractor` | Library: `extract::{js_file,ast,scope,cfg,lexical,jsdoc,regexp}`, `markup::{html,xml,xml_trap}` (HTML includes Vue single-file components, template files and Angular inline templates), `data::{json,yaml}`, `driver::{autobuild,main,args,path_matcher,pipeline,runner,trapcache,overlay,config,xml}` (`main` is the standalone extractor `codeql test run` uses), `ts_wrapper` (temporary TypeScript parser process of the Java extractor); thin binary `codeql-extractor-javascript` (`src/main.rs`) |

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

## jcorn parser

`parser/src/jcorn` ports `com.semmle.jcorn` and `JcornWrapper`. Entry point:
`jcorn::parse(&Config, SourceType, extension, Arc<str>) -> Result<ParseResult, Crash>` (Java
`JcornWrapper.parse`: a first attempt with `esnext` only (plus JSX for `.jsx` files), then a retry with every configured extension
and recoverable errors collected; a failed retry keeps its partial tokens and comments, like Java).
`Config` holds the `ExtractorConfig` fields the parser reads (`Config::new(experimental)` gives its
defaults); `SourceType` and `EcmaVersion` are the `ExtractorConfig` enums, shared with the extractor.
Angular template expressions (HTML attributes and `{{ }}` tags) use the same entry point with
`SourceType::AngularStyleTemplate`, which selects `AngularExpressionParser` like Java's
`SourceType#createParser`.
`Crash::StackOverflow` is Java's `StackOverflowError` (fail the file); Java runtime exceptions on
pathological input are panics carrying the exception's `toString()`.

- One `Parser` struct holds the state of the whole Java class chain
  `AngularExpressionParser -> CustomParser -> FlowParser -> ESNextParser -> JSXParser -> Parser`.
  The core is split like Acorn (`tokenize`, `context`, `expression`, `lval`, `statement`); each
  subclass is a module (`angular`, `custom`, `flow`, `esnext`, `jsx`) owned by its port task.
- Virtual methods: every Java method a subclass overrides has an entry point in `dispatch.rs` that
  calls the most-derived override. Overrides are named `<layer>_<method>` and live in their layer's
  module; the core's implementation is `base_<method>`. An override calls the next lower layer's
  function where Java calls `super` (`custom_parse_expr_atom` calls `esnext_parse_expr_atom`, which calls
  `jsx_parse_expr_atom`, which calls `base_parse_expr_atom`). Every Java override already has its
  function, initially a pure `super` call, so porting a layer only replaces bodies in its own module.
  Methods only a subclass declares and only it uses stay private to that module. A method a subclass
  declares and a further subclass overrides gets an entry point in `dispatch.rs` with the same
  pattern, like `jsx_read_chunk` (declared by `JSXParser`, overridden by `CustomParser`). Angular is
  chosen at runtime (`Parser::angular`), so its two entry points branch on it.
- Layer state lives in a per-layer struct field of `Parser` (`flow: FlowState`); extension token types
  (`TokenType::{JsxName, JsxText, JsxTagStart, JsxTagEnd, At, DoubleColon, BraceBarL, BraceBarR,
  DoubleDot}`) and token contexts (`TokContext::{JOTag, JCTag, JExpr}`) are core enum variants. The
  core's `token_type_update_context` delegates the JSX token types to `jsx_token_update_context`.
- The input is UTF-16 code units (`Input`), so offsets, columns and messages are Java's; `Input::text`
  maps a code unit range to a `Text` slice of the UTF-8 source. Token values are `TokVal` (`Src` ranges
  of the input, `Units` for decoded strings that may hold lone surrogates, `Num` for Java `Double`s).
- Nodes: allocate with `Parser::new_node`/`finish`/`finish_with_loc`; `finish_node(_at)` is Java's
  `finishNode(At)`. Use a fresh `loc_at(start)` for `new SourceLocation(start)` and the existing
  `LocId` where Java passes an existing `SourceLocation` (`node.getLoc()`), and the `Ast::make_*`
  factories for constructors with logic.
- Errors: `PResult<T> = Result<T, Error>`; `raise*` return `Err(Error::Syntax)`, `raise_recoverable*`
  record the error and continue when `Options::collect_recoverable_errors` is set (Java's
  `onRecoverableError`), otherwise fail. Speculative parsing (Flow's `State`) snapshots `tokens` and
  `recoverable_errors` and turns `collect_recoverable_errors` on while speculating (Java always
  installs a buffering handler); on reset it truncates both and restores the flag, on commit it
  keeps the buffered errors only if collection was on before. `comments` are not snapshotted (Java
  does not buffer comments either).
- Nesting: the entry points of recursive constructs (`parse_statement`, `parse_maybe_assign`,
  `parse_maybe_unary`, `parse_expr_atom`, `parse_binding_atom`, `to_assignable`, `check_lval`, Flow's
  type parser (`flow_parse_type`, `flow_parse_prefix_type`, `flow_parse_primary_type`) and
  `flow_parse_declare`, and the tokenizer's recursion over consecutive HTML comments) run under
  `Parser::guarded`, which fails with `Crash::StackOverflow` once parsing has used `jcorn::MAX_STACK`
  bytes of stack (sized so that every construct nests at least as deep as in Java with a warm JIT).
  Run the parser on a thread with at least `jcorn::STACK_SIZE` bytes of stack. New recursion that
  does not pass through one of these entry points needs its own `guarded` call. `parseExprOp`'s tail recursion is a loop.
- Tests: `parser/tests/jcorn.rs` compares dumps with JDUMP output checked in under `parser/tests/jcorn/`
  (synthetic inputs); `parser/examples/jcorn_diff.rs` runs the same comparison over JDUMP output of
  whole corpora.

## XML extraction

`markup::xml` replaces `AutoBuild#extractXml`'s `codeql database index-files --language xml` child
(deviation D3). `index_files(working_dir, extensions, &XmlOutput, log)` selects the files like
`codeql resolve files --include-extension <ext> --size-limit 10m` under the database's source root
(`database_source_root`) and extracts them in order into the JavaScript TRAP directory and source
archive, like the XML extractor's `SimpleExtractor` and `StAXXmlPopulator`. The parser is a port of
Woodstox 3.2.4 (`markup::xml::wstx`, Apache-2.0) that keeps Woodstox's buffer sizes, lazy text
reading and error states, because the populator's error recovery depends on them. Files are
extracted sequentially: Woodstox's thread-local buffer recycler hands buffers (and their stale
contents) from one file to the next. A Java `Error` (a `StackOverflowError` beyond the guards
below) ends the XML phase like it ends the Java XML extractor; its exit status was ignored.
`driver::xml` runs it when `CODEQL_DIST` is set (otherwise it still runs the legacy `odasa`), with
zstd TRAP (D2), and prints the extractor's lines as `index-files` relays them (`[<time>]
[build-stdout] [<time>] [WARN] ...`); the CLI's progress messages and logback's duplicate lines are
not reproduced. Parse retries that a decoding error keeps moving until the `int` character offset
overflows are fast-forwarded to the same end state (`populator::RetryShift`).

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
- Stack budget: files are extracted on threads with `driver::runner::WORKER_STACK_SIZE` (1 GiB, 2 GiB
  in unoptimised builds; reserved virtually and committed only as used; Java uses `-Xss16m`). If the
  reservation is refused (`ulimit -v`, strict overcommit), the driver exits with status 1 and a message
  naming the size, rather than running on smaller stacks. Recursive components must fit
  their worst case at Java's depth into it, together with what they nest inside, and record it here:

  | Component | Stack per level (release) | Java's max depth (`-Xss16m`) | Guard | Worst case | Nests inside |
  |---|---|---|---|---|---|
  | TypeScript parser (tsrs, `ts::parse`; T1, T2) | ≤ ~1.8 KiB per estimate unit measured (`ts::parse::nesting_estimate` counts constructs tsrs parses recursively, and binary operators at 1/16 for its post-parse `import.meta` search); budget 8 KiB | Node ~22.7k (estimate) | `MAX_NESTING` = 131,072 | ≤ 1 GiB by construction (`PARSER_STACK_SIZE`) | TS file or HTML/Vue TS snippet, at the top of the file's extraction |
  | TypeScript converter (`ts::convert`) and tree walks (token rescan walk, the temporary wrapper JSON emitter; T2) | ≤ ~1.1 KiB per tree level measured (debug ~3.3 KiB) | Java (D1 reference) ~51.2k levels (comma sequences; `!` 45.6k, `+` 23k) | `ts::parse::MAX_DEPTH` = 60,000 | ~66 MiB (debug ~200 MiB) | after parsing, at the top of the file's extraction |
  | JSDoc type parser (`parser::jsdoc`) | 0.75–1.6 KiB (debug 4–6 KiB) | ~148.8k nested `(…)` | `MAX_TYPE_NESTING` = 150,000 | ~240 MiB (debug ~0.9 GiB) | JS extraction after the AST walk (Java `JSExtractor`), so shallow; JS may sit in an HTML `<script>` |
  | Regexp parser and extractor | iterative | ~77.8k groups | 90,000 groups / 180,000 v-flag classes | small | regexp literals during the JS AST walk |
  | JSON parser and extractor | iterative | warm: 74.4k arrays / 84.4k objects (then out of a 27 GiB heap); cold: ~35.3k / ~33.1k | `MAX_DEPTH` = 100,000 | small | `.json` files |
  | YAML parser and extractor | iterative | warm: 69.3k–94.5k collections (varies by run), 415.6k comments after `key:`; cold: 85.5k flow sequences, 311k comments | 110,000 collections / 480,000 comments | small | `.yml`/`.yaml` files, top level |
  | jcorn (`parser::jcorn`) | ≤ ~1.8 kB (debug ~5×) | ~5.8k–150k depending on construct and JIT warmth | stack used > `MAX_STACK` (256 MiB; debug 1 GiB) | `STACK_SIZE` = 272 MiB (debug 1 GiB + 16 MiB) | JS file or HTML `<script>`, at the top of the file's extraction |
  | CFG extraction (`extract::cfg`) | ≤ ~730 B per AST level (arrow functions; 230–600 B per node otherwise; debug several times more) | warm: 129.8k array patterns, 114.4k blocks, 96k `new` (for most shapes the CFG extractor stops Java first, e.g. 38.0k member expressions; varies by run); cold: 19.1k blocks, 23.6k member expressions | `MAX_DEPTH` = AST's + 1 (200,001): never below the AST's | ~145 MiB (`CFG_STACK_SIZE` 256 MiB; runs after AST extraction on the same worker, both budgeted) | JS/TS file or HTML `<script>`, after its AST extraction; for HTML in a JS template string, on top of the outer AST walk, whose depth counts towards the inner AST's guard |
  | AST extraction (`extract::ast`; scope collection is iterative) | 100–700 B per node (member ~145 B, binary ~600 B, arrow ~680 B; debug several times more) | warm: 173.4k unary operators (as deep as jcorn parses), 129.8k member expressions (74.5k–129.8k by run), JSX ≤ 60.6k elements, Flow types add no nodes; cold: ~104k member expressions | `MAX_DEPTH` = 200,000, counting the depth of an enclosing extraction (HTML template) | ~140 MiB (`AST_STACK_SIZE` 256 MiB) | JS/TS file or HTML `<script>`, after parsing |
  | `JSON_OBJECT_START` check of `.js` files (`js_file::looks_like_json_object`) | iterative | 80k–120k characters of the first key (JIT-dependent) | 125,000 characters | none | JS file, before parsing |
  | HTML/Vue parser and DOM walk (`markup::html`) | iterative | no limit seen (3,000-deep fixtures) | none needed | small | HTML files; scripts are extracted from within the walk at depth 0. HTML in a JS `template:` string is extracted at the AST depth of the string, and its scripts are parsed and extracted on top of that: AST (`ast::MAX_DEPTH`) plus jcorn's `STACK_SIZE` |
  | XML DTD content models (`markup::xml::wstx::dtd::reader`) | iterative | ~5,250 nested groups (cold JIT; less when warm) | `MAX_CONTENT_SPEC_DEPTH` = 5,300 | small | XML files (XML phase) |
  | XML entity locations (`markup::xml::wstx::input`) | iterative | ~4,050 nested entity expansions | `MAX_LOCATION_DEPTH` = 4,060 | small | XML files (XML phase) |

  "Warm" depths were measured through `FileExtractor` in one JVM after warming up its JIT on corpus
  files and on the same shape, as in a long AutoBuild run; "cold" ones in a fresh JVM. A warm JIT
  usually goes much deeper, and its depth varies from run to run, so guards keep a margin above
  the deepest warm run.

  The largest single budget (the TypeScript parser's) sets the size, and compile-time assertions in
  `driver::runner` check it against `PARSER_STACK_SIZE` and `jcorn::STACK_SIZE + AST_STACK_SIZE`;
  components that nest inside each other add up, so when the TBD rows are filled in, check that the
  deepest chain (HTML element nesting → `<script>` → JS AST → regexp/JSDoc) still fits.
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
contains it (project, version/commit, licence, copyright, derived files). The JavaScript pack ships
these `NOTICE` files and the full licence and notice texts they refer to (`licenses/`) as
`tools/third-party/`; add any new crate `NOTICE` or licence text to `licenses/BUILD.bazel`. Code under
non-permissive licences (e.g. Jericho HTML, EPL/LGPL) must not be read or ported; reimplement its
observable behaviour clean-room.
