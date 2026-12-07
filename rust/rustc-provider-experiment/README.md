# Experimental rustc expansion provider

This directory documents an experiment, not a supported feature. It replaces
rust-analyzer's workspace loading and macro expansion with expansions recorded
by the Rust compiler, while keeping the existing syntax tree translation and
TRAP output. The provider is off unless explicitly enabled, supports only the
stable 1.99.0 toolchain, and falls back to the existing rust-analyzer path
whenever its capture is incomplete.

The branch is based on a rust-analyzer performance experiment
(`redsun82/rust-extractor-perf-experiment` at `a4cbf2e7`, with parallel file
extraction, dependency-ordered def-map priming, a proc-macro server pool and
workspace reuse), not on `main`. Measurements compare against that base, not
against the current state of the extractor.

## Architecture

Two components work together:

- **Capture driver** ([`driver/`](driver)): a `RUSTC_WRAPPER` built against
  the 1.99.0 compiler crates. It overrides the `resolver_for_lowering_raw`
  query so every macro invocation goes through a logging resolver, and writes
  one JSON capture per crate. A capture holds each expansion's kind, call-site
  and definition spans, its immediate parent, and its output: token streams
  with spans for procedural macros, transcription text otherwise. It also
  records the crate's actual `cfg`, environment, files and arguments.
- **Extractor provider** ([`../extractor/src/provider`](../extractor/src/provider)):
  runs `cargo check --all-targets --keep-going` with the driver, scoped with
  `-p` to the workspace members that own the extracted files, and extracts each
  crate as soon as its capture is written, overlapping compilation and
  extraction.

For each crate, the provider builds a small rust-analyzer database whose crate
graph comes from the captures. Macro calls are resolved from the capture rather
than by rust-analyzer name resolution. Declarative macros are re-transcribed
with rust-analyzer's `mbe` from the definition rustc resolved, so token
locations map back to source as they do today. Procedural macro outputs are
replayed from the captured token streams, and built-in macros go through
`hir_expand`. Nested expansions (`outer!(x)` expanding to `inner!(x)`) are
kept as separate expansions.

Each driver process expands a whole crate. Procedural macros that keep global
state across invocations, such as `enum_dispatch`, see the same single-process
behavior as a normal build.

Units that other units depend on are compiled normally, so later crates get
their metadata and compiled procedural macros. Their expansion is captured in
a separate capture-only process, with the same flags rust-analyzer uses
(`--test`, debug assertions off, `--cfg rust_analyzer` for local packages).
Leaf units (binaries and tests) capture in-process and stop after expansion.

### rust-analyzer machinery that remains

- `ra_ap_syntax` parsing and the existing translator and TRAP emitter.
- `hir_expand` and `mbe` for declarative and built-in macros.
- The per-crate database above, which serves the semantic queries the
  translator issues.
- The full rust-analyzer path, used for fallback, for inputs without a Cargo
  workspace, and for nightly toolchains.

The provider skips the rust-analyzer workspace load and the `cargo metadata`
dependency resolution. It only runs `cargo metadata --no-deps` to select
workspace members.

### Standard library

The standard library is captured once per toolchain and target by building it
from the `rust-src` component through the driver
([`scripts/capture-std.sh`](scripts/capture-std.sh)). The extractor reads that
capture for every database. This step is not part of the per-database times
below.

### Fallback

On any of the following, the provider discards its staged TRAP files and
source archive, and the extractor runs the existing rust-analyzer path
unchanged:

- a Cargo error outside `rustc`, such as a failing build script, a missing
  dependency or an invalid manifest;
- a `rustc` failure in a unit other crates depend on;
- a fresh unit with no capture.

A `rustc` error in a leaf unit after expansion does not cause a fallback. The
conditions are defined in [`provider/mod.rs`](../extractor/src/provider/mod.rs).

## Prerequisites

- Linux x86_64. Other platforms are untested.
- `rustup` with the `1.99.0` toolchain and the `rustc-dev`, `llvm-tools` and
  `rust-src` components. [`driver/rust-toolchain.toml`](driver/rust-toolchain.toml)
  lists them, so `rustup` installs them on first use.
- Bazel (or Bazelisk), to build the extractor pack as described in
  [`rust/README.md`](../README.md).
- A CodeQL CLI release on `PATH`, or its path in `CODEQL`.
- Network access to crates.io for the fixtures' dependencies.

The driver uses `rustc_private` crates, which a stable toolchain accepts only
with `RUSTC_BOOTSTRAP=1`. The scripts set it to build the driver and to
capture the standard library. The toolchain used to analyze the input is the
unmodified 1.99.0 release, and no compiler patch is involved.

## Running the experiment

All scripts are in [`scripts/`](scripts) and write to `RUSTC_PROVIDER_WORK`,
which defaults to `rustc-provider-experiment` under `TMPDIR`, or `/tmp`.

Build the driver and the extractor pack:

```bash
rust/rustc-provider-experiment/scripts/build.sh
```

Capture the standard library:

```bash
rust/rustc-provider-experiment/scripts/capture-std.sh
```

Compare the provider with rust-analyzer on the fixtures:

```bash
rust/rustc-provider-experiment/scripts/fixtures.sh
```

For each fixture this creates one database per mode and prints, for every
query in [`queries/`](queries), the rows found only with rust-analyzer
(`only-a`) and only with the provider (`only-b`). It also prints the provider's
summary line, or the reason it fell back. The inputs under `fixtures/gate` test
fallback and partial failures.

### Enabling the provider directly

With the pack from `build.sh`, set two variables for `codeql database create`:

```bash
export CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER=$RUSTC_PROVIDER_WORK/driver-target/release/expn-driver
export CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_STD=$RUSTC_PROVIDER_WORK/std/cap
codeql database create --language=rust --build-mode=none \
  --search-path=$RUSTC_PROVIDER_WORK/pack --source-root=<project> <database>
```

[`scripts/create-db.sh`](scripts/create-db.sh) wraps this. The provider is
skipped when the selected toolchain is not 1.99.0.

## Benchmarks

[`scripts/bench.sh`](scripts/bench.sh) runs the measurement used below: paired
cold `database create` runs through finalization, alternating which mode runs
first, each with a fresh database and scratch directory. It records wall time,
peak resident memory of the whole process tree and CPU time.

The recorded runs used CodeQL CLI 2.27.6, `-j8 -M8000`, CPUs pinned to 8
hardware threads (4 physical cores), dependencies prefetched and Cargo offline,
on a shared host. The comparison side is the same extractor without the
provider, at the base commit. Every provider run used the provider, with no
fallbacks.

Inputs:

| input | repository | commit | source root |
|---|---|---|---|
| ripgrep | BurntSushi/ripgrep | `3e85c6c148fdce38a99ceeb9d2780dc7b03b4a4f` | repository root |
| tokio | tokio-rs/tokio | `bc38d827d2c0745120683e5e6a4e7fa2c4d32f98` | repository root |
| vmgs | microsoft/openvmm | `c47844ce83f6b2e0f0270326568afdb2445e180e` | `vm/vmgs/vmgs` |

Medians of 3 runs:

| input | rust-analyzer | provider | speedup | peak memory, rust-analyzer | peak memory, provider |
|---|---|---|---|---|---|
| ripgrep | 38.1 s | 32.5 s | 1.17x | 3.35 GiB | 3.52 GiB |
| tokio | 72.4 s | 62.4 s | 1.16x | 3.91 GiB | 3.74 GiB |
| vmgs | 128.7 s | 48.2 s | 2.67x | 4.86 GiB | 3.44 GiB |
| vmgs, narrowed workspace | 86.4 s | 45.3 s | 1.91x | 3.96 GiB | 3.56 GiB |

[`results/runs.csv`](results/runs.csv) has the individual runs. The ripgrep
and tokio runs used an earlier commit of this branch (`2335d42939f`). Single
runs at the final commit took 32.5 s and 62.5 s and produced the same facts,
apart from `OUT_DIR` paths.

Only the ripgrep and tokio rows compare equal scope. On vmgs, the provider
checks only `vm/vmgs/vmgs` and its dependencies, while rust-analyzer loads the
whole OpenVMM workspace and extracts library files for all of it. Part of that
gain comes from scoping, which the rust-analyzer path could also adopt. The
"narrowed workspace" row sets `members = ["vm/vmgs/vmgs"]` in the root
`Cargo.toml` for both modes. That alone makes rust-analyzer 1.49x faster, but
its workspace still includes the path dependencies, so the row does not fully
remove the scoping effect either.

The provider uses about 15% more CPU time than rust-analyzer on ripgrep and
tokio, and less on vmgs. A fallback costs the Cargo time spent before the
failure on top of the rust-analyzer path: 13% on tokio with an injected type
error in a library crate, and 72% on the whole OpenVMM workspace before `-p`
scoping, where unrelated build scripts fail.

## Known differences from rust-analyzer

The fixtures match rust-analyzer on every comparison query. On the benchmark
inputs and the QL tests, the remaining differences fall into these classes:

- **Expansions rust-analyzer fails on.** The provider expands some calls that
  rust-analyzer cannot, for example a `concat!` in the
  `extractor-tests/macro-expansion` test, and tokio's `tokio-test` macros
  behind a dev-dependency cycle.
- **Syntax fixup.** rust-analyzer inserts a `;` into some attribute macro
  inputs before expansion. The provider uses the real input, so some locations
  inside those expansions differ.
- **Invisible delimiters.** A few spans differ where macro input is wrapped in
  invisible delimiters.
- **`cfg`-disabled macro calls.** rustc never expands calls in code removed by
  `cfg`. rust-analyzer expands some of them, for example an `unreachable!` in a
  statement disabled by a feature. The provider has no expansion for those.
- **Library scope.** rust-analyzer extracts library crates that are resolved
  but never built, such as the vendored dev-dependencies of the standard
  library. Some path and call targets that exist only in those crates
  disappear.
- **Crate configuration.** Features and `cfg` options are those of each actual
  compiler invocation, rather than rust-analyzer's unified view. Crates outside
  the workspace lack the `rust_analyzer` cfg atom and gain atoms only `rustc`
  sets, and the order of the standard library's own dependencies follows
  `rustc`.
- **Generated files.** Files written to `OUT_DIR` live under the provider's own
  target directory, so their paths differ.

With the provider enabled, the QL tests in `rust/ql/test` pass except for
`extractor-tests/macro-expansion` (the `concat!` gain above) and
`extractor-tests/crate_graph` (library scope and dependency order). Test
directories with deliberately invalid code fall back to rust-analyzer.

## Limitations

- The driver depends on compiler internals and must be updated with every
  toolchain the provider supports. It reproduces the body of
  `resolver_for_lowering_raw` from the 1.99.0 compiler.
- Packaging is unsolved: the driver needs a `rustc-dev` build matching the
  toolchain used for extraction, which the extractor distribution does not
  ship.
- Building the inputs runs their build scripts and procedural macros, as the
  rust-analyzer path already does.
- The code keeps timeline and debug instrumentation
  (`CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_TIMELINE`,
  `CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_DEBUG`) and some dead code.
- Behavior on a broad corpus, the fallback rate and memory at scale have not
  been measured.
