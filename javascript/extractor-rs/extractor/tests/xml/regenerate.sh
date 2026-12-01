#!/bin/sh
# Regenerates output/ from the CodeQL XML extractor, run as `codeql database index-files
# --language xml --size-limit 10m --include-extension xml` would run it on input/, with a
# project layout that maps input/ to /:
#   CODEQL_DIST=/path/to/codeql ./regenerate.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dist=${CODEQL_DIST:?set CODEQL_DIST to a CodeQL CLI distribution}
work="$here/work"
rm -rf "$work" "$here/output"
mkdir -p "$work" "$here/output"
"$dist/codeql" resolve files --include-extension=xml --size-limit=10m "$here/input" > "$work/list"
printf '%s//\n' "$here/input" > "$work/layout"
CODEQL_PATH_TRANSFORMER="$work/layout" SEMMLE_LOG_LEVELS=com.semmle.cli.SimpleExtractor.Stats=info \
  "$dist/tools/linux64/java/bin/java" -jar "$dist/xml/tools/xml-extractor.jar" \
  --fileList="$work/list" --outputDir="$work/trap" --sourceArchiveDir="$work/src" > "$work/log" 2>&1 || true
sed "s|^$here/input/||" "$work/list" > "$here/output/files.txt"
(cd "$work/src" && find . -type f | sed 's|^\./||' | LC_ALL=C sort) > "$here/output/archive.txt"
(cd "$work/trap" && find . -name '*.trap.gz' | sed 's|^\./||') | while read -r t; do
  mkdir -p "$(dirname "$here/output/$t")"
  gzip -dc "$work/trap/$t" > "$here/output/${t%.gz}"
done
# The semmle appender's lines (not logback's copies), without timestamps and timings.
grep -E '^(\[|          )' "$work/log" | sed -e 's/^\[[0-9-]* [0-9:]*\] //' \
  -e "s|$here/input/|<input>/|g" -e 's/in [0-9]* ms; produced [0-9]* bytes/in T ms; produced B bytes/' \
  > "$here/output/log.txt"
rm -rf "$work"
