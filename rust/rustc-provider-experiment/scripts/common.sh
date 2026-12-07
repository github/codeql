# Shared settings for the experiment scripts. Source this file; do not run it.
EXP_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
REPO_ROOT=$(cd "$EXP_DIR/../.." && pwd)
TOOLCHAIN=1.99.0
WORK=${RUSTC_PROVIDER_WORK:-${TMPDIR:-/tmp}/rustc-provider-experiment}
CODEQL=${CODEQL:-codeql}
PACK=$WORK/pack
DRIVER=$WORK/driver-target/release/expn-driver
STD_CAP=$WORK/std/cap
JOBS=${JOBS:-8}
