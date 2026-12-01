#!/bin/sh
# Regenerates ../tables.rs and the test vectors from the decoders of a JVM. Pass the `java`
# binary of the JDK bundled with the CodeQL CLI (e.g. `codeql/tools/linux64/java/bin/java`).
set -eu

java="${1:?usage: $0 <path to java>}"
here="$(cd "$(dirname "$0")" && pwd)"

"$java" -Xmx8g "$here/GenCharsets.java" "$here/../tables.rs"
"$java" -Xmx1g "$here/GenTestVectors.java" "$here/../../../../tests/charset/vectors.txt"
