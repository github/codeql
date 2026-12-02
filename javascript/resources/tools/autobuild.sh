#!/bin/sh

set -eu

# The extractor reads CODEQL_THREADS itself; it does not bound its memory by CODEQL_RAM.
# Exec the extractor by absolute path rather than via `exec env`: under build tracing (e.g. a
# database cluster with traced languages) the tracer resolves `env` on PATH without checking the
# execute bit, so a non-executable `env` script on PATH would run instead of the extractor.
SEMMLE_DIST="$CODEQL_EXTRACTOR_JAVASCRIPT_ROOT"
LGTM_SRC="$(pwd)"
export SEMMLE_DIST LGTM_SRC
exec "$CODEQL_EXTRACTOR_JAVASCRIPT_ROOT/tools/${CODEQL_PLATFORM}/extractor" autobuild
