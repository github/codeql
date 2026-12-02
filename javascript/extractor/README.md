# JavaScript extractor

The JavaScript/TypeScript extractor is written in Rust; its source code is in
[`../extractor-rs`](../extractor-rs) (see its `CONTRACTS.md` for the crate layout and conventions).
It is shipped in the JavaScript pack as `tools/<platform>/extractor`:

- `extractor autobuild` extracts a source tree into the database being created. It is what
  `codeql database create` runs (through `tools/autobuild.sh`/`.cmd`), configured by the
  `LGTM_*` and `CODEQL_EXTRACTOR_JAVASCRIPT_*` environment variables.
- `extractor extract [OPTIONS] FILE...` extracts the given files and directories. `codeql test run`
  uses it for the tests of the JavaScript and Actions packs; `extractor extract --help` lists the
  options.

It extracts JavaScript (including JSX, Flow and some historic dialects), TypeScript (parsed with
[tsrs](https://github.com/oxc-project/tsrs), a Rust port of the TypeScript 7 parser), HTML, Vue
and template files, JSON, YAML and, with `LGTM_INDEX_XML_MODE=ALL`, XML. Neither Node.js nor a JVM
is needed.

## Architecture

The extractor is a Cargo workspace of six crates in `../extractor-rs` (dependencies point
downwards):

- `extractor` (`codeql-js-extractor`): the binary and the extraction itself. `driver` finds and
  classifies the files, schedules them on a thread pool (HTML files first, which may set
  TypeScript scripts aside, then TypeScript, then everything else), and runs the per-file
  pipeline: decoding the text, the source archive, the TRAP cache and the extractor of the file
  type. `extract` turns JavaScript and TypeScript syntax trees into facts (AST, scopes, control
  flow, tokens and comments, JSDoc, regular expressions), `markup` handles HTML (with Vue and
  templates) and XML, `data` handles JSON and YAML, and `text` decodes the source bytes.
- `parser` (`codeql-js-parser`): the JavaScript parser (jcorn, with its JSX, Flow and other
  dialect extensions) and the JSON, JSDoc and regular expression parsers.
- `ts` (`codeql-js-ts`): parses TypeScript with tsrs and converts its tree into the shared AST.
- `ast` (`codeql-js-ast`): the shared syntax tree and parse results.
- `trap` (`codeql-js-trap`): writing TRAP files, the source archive and diagnostics.
- `java` (`codeql-js-java`): the details of Java's runtime that the output depends on (number
  formatting, character classes, error messages), since the output matches the Java extractor's.

`../extractor-rs/CONTRACTS.md` describes the conventions of the code in more detail.

## Building and testing

From the root of the repository:

```
P="-p codeql-js-java -p codeql-js-trap -p codeql-js-ast -p codeql-js-parser -p codeql-js-ts -p codeql-js-extractor"
cargo build -p codeql-js-extractor --release   # target/release/codeql-extractor-javascript
cargo test $P
cargo fmt $P --check
cargo clippy $P --all-targets -- -D warnings
bazel build //javascript/extractor-rs/...
```

## Differences from the Java extractor

This extractor replaced a Java extractor (with a Node.js process for parsing TypeScript), whose
observable behaviour it reproduces, with these intentional differences:

1. TypeScript is parsed as TypeScript 7 parses it, not TypeScript 5.9: newer syntax (for example
   `import source` and `typeof a.#p`) is accepted, and a few constructs that TypeScript 5.9
   accepted are syntax errors, so those files get no AST (for example `1 + 1 as number * 2`, or
   JSDoc-only types such as `?T` in `.ts` files). Import assertions (`import ... assert { ... }`),
   which TypeScript 7 rejects, are still accepted. The first error reported for a file with
   syntax errors can differ.
2. TRAP files are compressed with zstd (`.trap.zst`) instead of gzip. The TRAP cache
   (`trap.cache.*` options) holds zstd entries under keys of its own, so it neither reads nor
   trims entries written by the Java extractor: the first run after the upgrade starts with a cold
   cache.
3. XML files (`LGTM_INDEX_XML_MODE=ALL`, or extensions mapped to `XML` in `LGTM_INDEX_FILETYPES`)
   are extracted inside the extractor instead of by a `codeql database index-files --language xml`
   child process, with the same TRAP. The console output of the XML extraction differs slightly:
   the CLI's progress messages and duplicated log lines are gone, and the statistics show the real
   number of bytes. A file whose decoding error used to keep the XML extractor retrying for hours is
   done at once, with the same result, and the empty TRAP file that a stack overflow left behind is
   removed.
4. `LGTM_INDEX_TYPESCRIPT_INSTALL_DEPS` is accepted and ignored: TypeScript is only parsed, so
   the installed dependencies were never used. The `package.json` scan for it and its log lines
   ("Main file set to ...") are gone too. The options of the Node.js TypeScript parser
   (`LGTM_TYPESCRIPT_RAM`, `SEMMLE_TYPESCRIPT_*`) are accepted and ignored.
5. Deeply nested code: every construct can nest at least as deeply as in the Java extractor
   (with its 16 MiB thread stack and a warmed-up JIT). Beyond a fixed, generous limit the file
   fails like a Java `StackOverflowError`: `Exception while extracting ...`, an internal-error
   diagnostic and exit status 1. Some pathological files that crashed the Java extractor now
   extract, for example a very long comment directly after `let` or `async`.
6. Inputs on which the Java extractor's memory use grew quadratically (for example a JSDoc
   `@type {a.a.a...}` with a huge qualified name) have a fixed limit above what the Java extractor
   handled with its default heap. Beyond it, the extraction fails like Java's
   `OutOfMemoryError`, with exit status 137.
7. A TypeScript file whose bytes decode differently in the extractor and as UTF-8 (for example
   CESU-8 encoded surrogates, or files read with a non-UTF-8 `LGTM_INDEX_DEFAULT_ENCODING`) made
   the Java extractor fail the whole run with exit status 1, because its TypeScript parser read
   the file again. The file is now parsed from the extractor's decoded text and extracted.
8. The memory of the extractor is not bounded: `CODEQL_RAM` is ignored. The Java extractor
   capped its heap at half of it and failed with exit status 137 beyond that; the Rust extractor
   only fails on the fixed limits of item 6.
9. HTML and Vue files with TypeScript scripts (`<script lang="ts">`) are always extracted afresh
   rather than from the TRAP cache. On a cache hit, the Java extractor replayed the cached TRAP
   without setting the scripts aside, so their TypeScript was silently not extracted.

When a file fails with an internal error, only the first line of Java's stack trace is printed
(there are no Java stack frames), and some messages are shorter: a few internal errors show a
bare `java.lang.NullPointerException` where the JDK gave details, and errors in a malformed
overlay change list lack Gson's `at line L column C path ...` suffix.

## Tables derived from the JDK

Some tables reproduce the behaviour of the JDK that the CodeQL CLI bundles (currently Temurin
25.0.5.1). Regenerate them when the bundled JDK changes, then run the tests:

- `../extractor-rs/java/src/chars.rs`, the `java.lang.Character` tables, from
  `../extractor-rs/java/tools`:
  `<codeql>/tools/<platform>/java/bin/java GenJavaCharTables.java > ../src/chars.rs`.
- `../extractor-rs/extractor/src/text/charset/tables.rs` and the test vectors for
  `LGTM_INDEX_DEFAULT_ENCODING`, the charset decoders:
  `../extractor-rs/extractor/src/text/charset/gen/generate.sh <codeql>/tools/<platform>/java/bin/java`
  (see the `README.md` next to it).

The XML name-character tables in `../extractor-rs/extractor/src/markup/xml/wstx/chars.rs` come
from the Woodstox 3.2.4 jar instead, through
`../extractor-rs/extractor/tools/GenXmlNameCharTables.java`; they only change with Woodstox.

## Tests

`tests/` holds the extractor's golden tests: for each group, the files in `input/` are extracted
with the options in `options.json`, and the TRAP must equal the files in `output/trap/`. They are
run by `cargo test -p codeql-js-extractor --test trap_goldens` (from the repository root), along
with the other tests of the crates in `../extractor-rs`.

`util/dotify-cfg.sh` turns the control flow graph in a TRAP file into a DOT graph.

## License

Like the CodeQL queries, the JavaScript extractor is licensed under the
[MIT License](https://github.com/github/codeql/blob/main/LICENSE) by [GitHub](https://github.com).
Some code is derived from other projects, whose licenses are noted in the `NOTICE` files of the
crates in `../extractor-rs` and in `../extractor-rs/licenses`.
