---
category: majorAnalysis
---
* The JavaScript/TypeScript extractor has been rewritten in Rust and now runs as a single native process. It no longer starts a Java virtual machine, and Node.js is no longer required to extract TypeScript. The extracted databases are the same as before, apart from the following:
  * TypeScript is parsed by a Rust port of TypeScript 7 instead of TypeScript 5.9. Newer syntax is supported, and a few constructs that TypeScript 5.9 accepted (for example `1 + 1 as number * 2`) are now reported as syntax errors. Import assertions (`import ... assert { ... }`) are still accepted, as with TypeScript 5.9.
  * TRAP files are written with zstd compression. The TRAP cache uses a new namespace for the zstd entries, so a cache populated by earlier versions is not reused.
  * The environment variables that configured the Node.js TypeScript parser (`LGTM_TYPESCRIPT_RAM`, `LGTM_TYPESCRIPT_RAM_RESERVE` and the `SEMMLE_TYPESCRIPT_*` variables), and `LGTM_INDEX_TYPESCRIPT_INSTALL_DEPS`, are accepted but ignored.
  * `CODEQL_RAM` is no longer used to limit the extractor's memory.
* `codeql test run` now extracts JavaScript test databases with the same Rust extractor. Earlier CodeQL CLI versions extract JavaScript tests with the removed `extractor-javascript.jar`, so they cannot run JavaScript tests with this version of the JavaScript pack.
