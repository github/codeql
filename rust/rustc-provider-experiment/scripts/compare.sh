#!/bin/bash
# Usage: compare.sh <database-a> <database-b> <output-dir> [query...]
# Runs the comparison queries on both databases and prints, per query, the
# number of rows only in a and only in b. Sorted CSVs are kept in <output-dir>.
set -euo pipefail
source "$(dirname "$0")/common.sh"
a=$1 b=$2 out=$3
shift 3
queries=${*:-ast expn attrexpn sem types diags}
run() {
  local db=$1 dir=$2 q
  mkdir -p "$dir"
  # one evaluation for all queries
  "$CODEQL" database run-queries -q -j"$JOBS" --rerun --search-path="$PACK" --additional-packs="$REPO_ROOT" \
    "$db" $(for q in $queries; do echo "$EXP_DIR/queries/$q.ql"; done) > "$dir/run.log" 2>&1
  for q in $queries; do
    "$CODEQL" bqrs decode --format=csv --no-titles \
      "$db/results/codeql/rustc-provider-experiment-queries/$q.bqrs" | LC_ALL=C sort > "$dir/$q.csv"
  done
}
run "$a" "$out/a"
run "$b" "$out/b"
for q in $queries; do
  echo "$q: only-a=$(LC_ALL=C comm -23 "$out/a/$q.csv" "$out/b/$q.csv" | wc -l)" \
    "only-b=$(LC_ALL=C comm -13 "$out/a/$q.csv" "$out/b/$q.csv" | wc -l)" \
    "rows-a=$(wc -l < "$out/a/$q.csv")"
done
