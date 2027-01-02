#!/usr/bin/env bash
# Measures an app shown on another machine (conditions 6-8 of docs/plans/remote-display.md):
# input to picture, scrolling, and the processor time of both sides at rest. Both sides run
# on this machine, over a line with a set round trip and rate. Takes a few minutes; run it
# with nothing else going on, on a machine with a GPU for the numbers of a real one.
#
#   scripts/measure-remote.sh [--rtt=MS] [--mbps=N] [--tries=N] [--wheel=POINTS] [PART...]
#
# PART is any of: typing click scroll rest (default: all). The defaults are the plan's
# 30 ms, 20 Mbps and 200 tries.
set -euo pipefail
cd "$(dirname "$0")/.."

parts=()
options=()
for arg in "$@"; do
  case "$arg" in
    --*) options+=("$arg") ;;
    *) parts+=("$arg") ;;
  esac
done
if [ "${#parts[@]}" -eq 0 ]; then
  parts=(typing click scroll rest)
fi

cargo run --quiet --release -p noa-gpui-platform --features native --example remote_bench -- \
  "${parts[@]}" ${options[@]+"${options[@]}"}
