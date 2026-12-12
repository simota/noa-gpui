#!/usr/bin/env bash
# One command for a person, an agent and CI (.github/workflows/ci.yml runs `--full`).
# Exit 0: every check below passed. Exit 1: the last line names those that did not,
# and each one's full output is in .verify/<name>.log. .verify/status.json records the
# result against a fingerprint of the working tree; .claude/hooks/verify-state.sh reads it
# after a resume or a compaction.
set -uo pipefail
cd "$(dirname "$0")/.."
mkdir -p .verify
rm -f .verify/*.log .verify/status.json

# The tree as it is on disk, untracked files included (ignored ones such as target/ not).
fingerprint() {
  local index
  index=$(mktemp)
  cp "$(git rev-parse --git-path index)" "$index" 2>/dev/null
  GIT_INDEX_FILE=$index git add -A . 2>/dev/null && GIT_INDEX_FILE=$index git write-tree
  rm -f "$index"
}
tree=$(fingerprint)

# CI denies warnings for every crate; do the same locally unless told otherwise.
: "${RUSTFLAGS:=-D warnings}"
export RUSTFLAGS

failed=()
results=()
run() { # run <name> <command> [args...]
  local name=$1
  shift
  local log=".verify/$name.log"
  printf '== %s\n' "$name"
  if "$@" >"$log" 2>&1; then
    printf '   ok\n'
    results+=("\"$name\": \"ok\"")
  elif [ "$name" = gpu ] && grep -q 'a GPU adapter is required' "$log" && [ -n "${swiftshader:-}" ]; then
    printf '   no GPU adapter (see %s): running the same tests on SwiftShader\n' "$log"
    results+=("\"$name\": \"not covered\"")
    no_gpu=1
  else
    printf '   FAILED: see %s\n' "$log"
    tail -n 40 "$log"
    failed+=("$name")
    results+=("\"$name\": \"failed\"")
  fi
}

# Software Vulkan shipped with Playwright's Chromium, for the gpu check without an adapter.
swiftshader=$(ls /opt/pw-browsers/chromium-*/chrome-linux64/vk_swiftshader_icd.json 2>/dev/null | head -n 1)

run fmt    cargo fmt --all --check
run clippy cargo clippy --workspace --exclude web --features demo/native --all-targets
run test   cargo test --workspace --exclude web --exclude noa-gpui-render-wgpu --features demo/native
# Renders offscreen and reads pixels back: needs a GPU adapter (CI uses Mesa lavapipe).
run gpu    cargo test -p noa-gpui-render-wgpu --features native
# SwiftShader is no real GPU, so this run is named gpu-swiftshader and gpu stays
# listed under "not covered".
if [ -n "${no_gpu:-}" ]; then
  run gpu-swiftshader env VK_ICD_FILENAMES="$swiftshader" cargo test -p noa-gpui-render-wgpu --features native
fi

full=false
if [ "${1:-}" = "--full" ]; then
  full=true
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
[ "$full" = false ] && echo "skipped without --full: clippy-webgpu, clippy-webgl2, bench, bench-table, bench-desktop, commits"

result=ok
[ "${#failed[@]}" -gt 0 ] && result=failed
# A file edited while the checks ran leaves them describing neither state.
[ "$(fingerprint)" != "$tree" ] && result=stale
checks=$(IFS=,; echo "${results[*]}")
printf '{"tree": "%s", "head": "%s", "result": "%s", "full": %s, "checks": {%s}, "finished": "%s"}\n' \
  "$tree" "$(git rev-parse HEAD)" "$result" "$full" "$checks" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  >.verify/status.json

if [ "$result" = stale ]; then
  echo "verify: STALE: files changed while the checks ran; run it again"
  exit 1
fi
if [ "${#failed[@]}" -gt 0 ]; then
  printf 'verify: FAILED: %s\n' "${failed[*]}"
  exit 1
fi
echo "verify: ok"
