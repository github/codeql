# Extractor dependency notices

Each extractor that ships third-party code has a generated, checked-in `NOTICES` file in its
directory. It contains only metadata and references: the legal texts themselves are shared in the
CLI distribution's `Open-Source-Notices` directory, not copied into this repository. Extractor-only
archives rely on that directory from the CLI. `notices.py` renders and parses this format.

Go has its own generator; see [`go/README.md`](../../go/README.md#extractor-dependency-notices).

## JavaScript extractor

The JavaScript extractor inventories production dependencies from the TypeScript parser wrapper's
`package.json` and `package-lock.json`. See [`javascript/README.md`](../../javascript/README.md)
for regeneration and review instructions.

## Rust-based extractors

The Python, Ruby, Rust, Unified and C/C++ (`bmn`) extractors use the Cargo adapter in this
directory, through the `rust_notices` macro of [`rust_notices.bzl`](../bazel/rust_notices.bzl):

* An aspect follows the shipped binaries' link dependencies for every platform in the CodeQL
  bundle, so only crates actually linked into a shipped binary are listed, not development
  dependencies. Analysis-only C++ and Swift toolchains make this possible from any host.
* `cargo_facts.py` extracts each crate's license expression, license files and copyright lines.
* `cargo_notices.py` picks a license with a shared text (preferring Apache-2.0, then MIT), and
  attaches copyright lines where the license requires them.

After changing Rust dependencies, regenerate and commit the extractor's `NOTICES`:

```sh
bazel run //<extractor>:notices-generate
```

`//<extractor>:notices-test` fails while the checked-in file is stale. Generation fails, listing every
problem at once, when:

* No license alternative of a crate has a shared text in `LICENSE_TEXTS` in `cargo_notices.py`.
  Check that the license is acceptable. Then add its text to the shared `Open-Source-Notices`
  directory, and map its SPDX identifier in `LICENSE_TEXTS`. Generic texts whose copyright varies
  per package start with `[See NOTICES file for each package's copyright notice]`, and need the
  identifier in `NEEDS_COPYRIGHT`.
* A crate needs its copyright reviewed, because none was detected, or it ships a NOTICE file with
  Apache-2.0. Add a reviewed entry to [`crate_reviews.py`](crate_reviews.py).
* Native (C, C++ or Swift) code is linked into a Rust binary. Add an entry to the extractor's
  `notices-extras.json` that `covers` the reported targets.

`notices-extras.json` also lists third-party code that is not a crate, such as vendored sources or
grammars embedded in first-party crates. Its entries have a `name`, `version`, `origin`, SPDX
`license`, the shared `license_files`, and optionally `copyright`, `notice_files` and `covers`.

The public check needs no private files. CLI bundle packaging separately requires every referenced
legal file to exist.
