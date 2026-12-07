#!/bin/bash
# Usage: bench.sh <source-root> <name> [repetitions]
# Paired cold `database create` runs, alternating which mode runs first. Each
# run uses a fresh database and scratch directory and records wall time, peak
# process-tree RSS and CPU time. Pin CPUs with CPUS (default 0-7).
set -euo pipefail
source "$(dirname "$0")/common.sh"
src=$1 name=$2 reps=${3:-3}
for ((r = 0; r < reps; r++)); do
  if ((r % 2 == 0)); then order="ra provider"; else order="provider ra"; fi
  for mode in $order; do
    d=$WORK/bench/$name/$mode/$r
    rm -rf "$d"
    mkdir -p "$d"
    env=()
    if [ "$mode" = provider ]; then
      env=(CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER="$DRIVER" CODEQL_EXTRACTOR_RUST_RUSTC_PROVIDER_STD="$STD_CAP")
    fi
    start=$(date +%s.%N)
    status=0
    env "${env[@]}" CARGO_NET_OFFLINE=true taskset -c "${CPUS:-0-7}" \
      python3 "$EXP_DIR/scripts/rss-sampler.py" "$d/peak_rss_kib.txt" \
      "$CODEQL" database create -q --overwrite --language=rust --build-mode=none -j"$JOBS" -M8000 \
      --source-root="$src" --search-path="$PACK" "$d/db" > "$d/create.log" 2>&1 || status=$?
    wall=$(echo "$(date +%s.%N) - $start" | bc)
    echo "$name,$mode,$r,$wall,$(cat "$d/peak_rss_kib.txt"),$(cat "$d/cpu_s.txt"),$status" | tee -a "$WORK/bench/runs.csv"
  done
done
