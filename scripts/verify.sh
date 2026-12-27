#!/usr/bin/env bash
# One command for a person, an agent and CI (.github/workflows/ci.yml runs `--full`).
# Exit 0: every check below passed. Exit 1: the last line names those that did not,
# and each one's full output is in .verify/<name>.log.
# `--only <check>` runs that check alone and `--except <check>` every other one, so that
# CI can run the two side by side; neither ends in "verify: ok", which means all of them.
set -uo pipefail
cd "$(dirname "$0")/.."
full= only= except=
while [ $# -gt 0 ]; do
  case $1 in
    --full) full=1 ;;
    --only) only=${2:?--only needs a check}; shift ;;
    --except) except=${2:?--except needs a check}; shift ;;
    *) echo "verify: unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done
mkdir -p .verify
rm -f .verify/*.log

# CI denies warnings for every crate; do the same locally unless told otherwise.
: "${RUSTFLAGS:=-D warnings}"
export RUSTFLAGS

failed=()
found=
run() { # run <name> <command> [args...]
  local name=$1
  shift
  if [ "$name" = "$only$except" ]; then found=1; fi
  if [ -n "$only" ] && [ "$name" != "$only" ]; then return; fi
  if [ "$name" = "$except" ]; then return; fi
  local log=".verify/$name.log"
  printf '== %s\n' "$name"
  if "$@" >"$log" 2>&1; then
    printf '   ok\n'
  else
    printf '   FAILED: see %s\n' "$log"
    tail -n 40 "$log"
    failed+=("$name")
  fi
}

run fmt    cargo fmt --all --check
run clippy cargo clippy --workspace --exclude web --features demo/native --all-targets
run test   cargo test --workspace --exclude web --exclude noa-gpui-render-wgpu --features demo/native
# Renders offscreen and reads pixels back: needs a GPU adapter (CI uses Mesa lavapipe).
run gpu    cargo test -p noa-gpui-render-wgpu --features native
# Without an adapter, run the same tests on SwiftShader (software Vulkan, shipped with
# Playwright's Chromium) when it is installed. It is no real GPU, so the run is named
# gpu-swiftshader and gpu stays listed under "not covered".
if [ "${failed[*]: -1}" = gpu ] && grep -q 'a GPU adapter is required' .verify/gpu.log; then
  icd=$(ls /opt/pw-browsers/chromium-*/chrome-linux64/vk_swiftshader_icd.json 2>/dev/null | head -n 1)
  if [ -n "$icd" ]; then
    unset 'failed[${#failed[@]}-1]'
    no_gpu=1
    run gpu-swiftshader env VK_ICD_FILENAMES="$icd" cargo test -p noa-gpui-render-wgpu --features native
  fi
fi

if [ -n "$full" ]; then
  run clippy-webgpu cargo clippy -p web -p demo --target wasm32-unknown-unknown --features web/webgpu
  run clippy-webgl2 cargo clippy -p web -p demo --target wasm32-unknown-unknown --features web/webgl2
  run bench env BENCH_ROWS=2000 cargo bench -p noa-gpui-core --bench ui_tree
  # Each fails when any frame takes longer than 16 ms.
  run bench-table   cargo bench -p noa-gpui-core --bench table
  run bench-desktop cargo bench -p noa-gpui-core --bench desktop
  # Conventional Commits subjects on this branch (needs origin/main, or VERIFY_BASE).
  run commits ./scripts/check-commits.sh
fi

[ -n "${no_gpu:-}" ] && echo "not covered: gpu on a GPU adapter (none here; gpu-swiftshader ran the same tests in software)"
echo "not covered: release builds per OS and the wasm-release builds (CI matrix jobs only), the MSRV (rust-version 1.90), running the web build in a browser, secret scanning"
if [ "${#failed[@]}" -gt 0 ]; then
  printf 'verify: FAILED: %s\n' "${failed[*]}"
  exit 1
fi
if [ -n "$only$except" ]; then
  # A name that matches no check must not pass as if it had run.
  if [ -z "$found" ]; then
    echo "verify: FAILED: no check named $only$except"
    exit 1
  fi
  echo "verify: part ok (${only:+only $only}${except:+all except $except})"
  exit 0
fi
echo "verify: ok"
