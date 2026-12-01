#!/bin/sh

set -eu

# The extractor reads CODEQL_THREADS itself; it does not bound its memory by CODEQL_RAM.
exec env SEMMLE_DIST="$CODEQL_EXTRACTOR_JAVASCRIPT_ROOT" \
    LGTM_SRC="$(pwd)" \
    "$CODEQL_EXTRACTOR_JAVASCRIPT_ROOT/tools/${CODEQL_PLATFORM}/extractor" autobuild
