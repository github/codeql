#!/bin/sh

set -eu

# The extractor reads CODEQL_THREADS and CODEQL_RAM itself.
exec env SEMMLE_DIST="$CODEQL_EXTRACTOR_JAVASCRIPT_ROOT" \
    LGTM_SRC="$(pwd)" \
    "$CODEQL_EXTRACTOR_JAVASCRIPT_ROOT/tools/${CODEQL_PLATFORM}/extractor" autobuild
