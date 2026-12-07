#!/bin/bash
# Captures the expansions of the standard library crates once per toolchain,
# by building them from the `rust-src` component through the driver.
set -euo pipefail
source "$(dirname "$0")/common.sh"
sysroot=$(rustc "+$TOOLCHAIN" --print sysroot)
host=$(rustc "+$TOOLCHAIN" -vV | sed -n 's/^host: //p')
dir=$WORK/std
rm -rf "$dir"
mkdir -p "$dir/dummy/src" "$STD_CAP"
printf '[package]\nname = "dummy"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n' > "$dir/dummy/Cargo.toml"
echo 'fn main() {}' > "$dir/dummy/src/main.rs"
cd "$dir/dummy"
start=$(date +%s.%N)
env RUSTUP_TOOLCHAIN="$TOOLCHAIN" RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$dir/target" CARGO_INCREMENTAL=0 \
  RUSTC_WRAPPER="$DRIVER" LD_LIBRARY_PATH="$sysroot/lib" EXPN_STD=1 EXPN_CAPTURE="$STD_CAP" \
  cargo check -j"$JOBS" -Zbuild-std=std,proc_macro,test -Zbuild-std-features=panic-unwind \
  --config "source.crates-io.replace-with='rust-vendor'" \
  --config "source.rust-vendor.directory='$sysroot/lib/rustlib/src/rust/library/vendor'" \
  --target "$host" > "$dir/check.log" 2>&1
rm -f "$STD_CAP"/dummy-*.json
rm -rf "$dir/target"
echo "captured $(ls "$STD_CAP" | wc -l) std crates in $(echo "$(date +%s.%N) - $start" | bc) s: $STD_CAP"
