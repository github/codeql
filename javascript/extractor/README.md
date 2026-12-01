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

This extractor replaced a Java extractor (with a Node.js TypeScript parser), whose observable
behaviour it reproduces, with these differences:

- TypeScript is parsed as TypeScript 7 parses it, not TypeScript 5.9: newer syntax is accepted, and
  a few constructs that TypeScript 5.9 accepted are syntax errors (for example `1 + 1 as number * 2`).
  Import assertions (`import ... assert { ... }`), which TypeScript 7 rejects, are still accepted.
- TRAP files are compressed with zstd (`.trap.zst`). The TRAP cache (`trap.cache.*` options) holds
  zstd entries under keys of its own, so it does not reuse entries written by the Java extractor.
- The memory of the extractor is not bounded: `CODEQL_RAM` is ignored. (The Java
  extractor capped its heap at half of it.) Pathological inputs that exhausted Java's heap fail
  the same way, with exit status 137, through fixed limits.
- The options of the Node.js TypeScript parser (`LGTM_TYPESCRIPT_RAM`, `SEMMLE_TYPESCRIPT_*`) and
  `LGTM_INDEX_TYPESCRIPT_INSTALL_DEPS` are accepted and ignored.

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
