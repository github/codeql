#!/bin/bash
# Usage: create-db.sh ra|provider <source-root> <database>
# Creates a database with the pack from build.sh, with or without the provider.
# The log is written to <database>.log.
set -euo pipefail
source "$(dirname "$0")/common.sh"
mode=$1 src=$2 db=$3
# rust-analyzer is verbose at info level; the provider's summary is logged at info.
case $mode in
  ra) env=(RUST_LOG="${RUST_LOG:-warn}") ;;
  provider) env=(RUST_LOG="${RUST_LOG:-info}" CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER="$DRIVER" CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_STD="$STD_CAP") ;;
  *) echo "unknown mode $mode" >&2; exit 2 ;;
esac
rm -rf "$db"
mkdir -p "$(dirname "$db")"
env "${env[@]}" "$CODEQL" database create -v --overwrite --language=rust \
  --build-mode=none -j"$JOBS" --source-root="$src" --search-path="$PACK" "$db" > "$db.log" 2>&1
grep -a -o 'rustc provider.*' "$db.log" | cut -c1-200 | sort | uniq -c || true
