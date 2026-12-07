#!/bin/bash
# Usage: fixtures.sh [fixture...]
# Copies each fixture to $WORK/src, creates a database with rust-analyzer and
# one with the provider, and compares them. Fixtures under gate/ are inputs the
# provider is expected to reject or hand back to rust-analyzer.
set -euo pipefail
source "$(dirname "$0")/common.sh"
cd "$EXP_DIR/fixtures"
fixtures=${*:-$(ls -d */ gate/*/ | grep -v '^gate/$' | sed 's:/$::')}
for f in $fixtures; do
  name=${f//\//-}
  src=$WORK/src/$name
  rm -rf "$src"
  mkdir -p "$(dirname "$src")"
  cp -r "$EXP_DIR/fixtures/$f" "$src"
  echo "== $f"
  "$EXP_DIR/scripts/create-db.sh" ra "$src" "$WORK/db/$name-ra" > /dev/null
  "$EXP_DIR/scripts/create-db.sh" provider "$src" "$WORK/db/$name-provider" | sed 's/^/  /'
  "$EXP_DIR/scripts/compare.sh" "$WORK/db/$name-ra" "$WORK/db/$name-provider" "$WORK/cmp/$name" | sed 's/^/  /'
done
