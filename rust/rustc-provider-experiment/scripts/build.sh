#!/bin/bash
# Builds the capture driver with the stable 1.99.0 toolchain and installs the
# extractor pack from this checkout into $WORK/pack.
set -euo pipefail
source "$(dirname "$0")/common.sh"
mkdir -p "$WORK"
# The driver links compiler-internal crates (`rustc_private`), which stable
# toolchains only allow with RUSTC_BOOTSTRAP.
(cd "$EXP_DIR/driver" && RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$WORK/driver-target" \
  cargo "+$TOOLCHAIN" build --release --locked)
rm -rf "$PACK"
(cd "$REPO_ROOT" && bazel run //rust:install -- --destdir "$PACK/rust")
echo "driver: $DRIVER"
echo "pack:   $PACK"
