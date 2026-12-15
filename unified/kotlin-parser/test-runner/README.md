# Kotlin parser parity

`cargo test -p kotlin-parser --test parity` compares the native sink output to
checked-in fixtures without downloading sources or running Java. A `.tree` row
contains a kind, UTF-8 start and exclusive end, and child count, in preorder.
Together with the original source this records the complete ordered LightTree,
including whitespace, punctuation, errors and empty nodes. No paths or JVM
object IDs enter the comparison.

The optional differential runner needs Python 3.9+, a JDK (17+) and Cargo.
From `unified/kotlin-parser`:

```sh
python3 test-runner/parity.py dump path/to/file.kt path/to/script.kts
python3 test-runner/parity.py check    # verify snapshots against the JVM
python3 test-runner/parity.py update   # regenerate snapshots only from the JVM
python3 test-runner/parity.py corpus   # native vs JVM, nonzero on any difference
python3 test-runner/parity.py bench    # in-process medians on the same corpus
```

`corpus` and `bench` default to **every** `.kt` and `.kts` below the Okio,
kotlinx.coroutines and Gradle Kotlin DSL roots pinned in `test-corpus.json`.
Supply explicit paths instead for a
focused run. The script caches source files and the checksum-verified JetBrains
Kotlin v2.5.0 compiler distribution in the workspace `target/kotlin-oracle`.
The Java driver invokes `KotlinLightParser.parse` directly with script mode
selected by extension, and expands the entire tree. It translates compiler
UTF-16 offsets to UTF-8 offsets without normalizing the input (including CRLF).
Corpus comparisons batch files to amortize JVM startup and report the first
differing row per file, plus a count of whole-file exact matches.
Only `corpus` caches compressed reference trees, keyed by source bytes, script
mode, compiler version and artifact digest, and the actual Java driver source.
Changing any of these invalidates the appropriate entries. Successful batches
are published with atomic renames; interrupted output is never reused. A
fully warm comparison neither invokes nor builds the JVM oracle. To measure a
cold reference run without deleting caches, use `corpus --refresh`. `check`,
`dump` and `update` always run the compiler. To test cache semantics locally,
run `python3 -B test-runner/test_cache.py`.

The throughput benchmark uses release Rust and a warmed JVM, reading files
before timing. Each implementation parses and counts every node once to warm
up, then seven more times; the reported median excludes process startup,
downloading, file I/O, snapshot formatting, and diffing. Compare the node
counts alongside throughput: speed does not imply parity.

On an Apple M3 Max with Temurin 17, all **286/286 files** matched
(178 `.kt`, 108 `.kts`; 1,537,773 bytes and 302,771 nodes). The median
parse-and-count was 24.1 ms in Rust versus 82 ms on the JVM. The full
comparison took 7.3 s with `--refresh` and 2.4 s with all 286 references
cached; both include the Cargo build check but exclude first-time downloads.
These figures describe the pinned corpus, not all Kotlin programs.
