#!/usr/bin/env bash
# Every Web e2e test, on both builds, in headless Chromium without a GPU
# (docs/plans/webgpu-parity.md):
#
#   ./apps/web/tests/run.sh                          # build both variants first
#   NOA_WEB_DIST=apps/web/dist ./apps/web/tests/run.sh   # test a build that is already there
#
# Needs what apps/web/build.sh needs, and Playwright with its Chromium (see
# clipboard.e2e.mjs). The parity test (render.e2e.mjs) runs once, with both builds;
# the others run once per build. Every suite runs; the exit status is non-zero if any
# failed, and the failed ones are named at the end.
set -uo pipefail
if [ -n "${NOA_WEB_DIST:-}" ]; then
  NOA_WEB_DIST=$(cd "$NOA_WEB_DIST" && pwd) || exit 1
  export NOA_WEB_DIST
fi
cd "$(dirname "$0")/../../.."

if [ -z "${NOA_WEB_DIST:-}" ]; then
  ./apps/web/build.sh || exit 1
fi

tests=apps/web/tests
failed=()

run() {
  local name=$1
  shift
  echo "== $name"
  if ! "$@"; then
    failed+=("$name")
  fi
}

run "render (webgpu against webgl2)" node --test "$tests/render.e2e.mjs"
for backend in webgpu webgl2; do
  run "clipboard, files, view state, demos ($backend)" env NOA_WEB_BACKEND="$backend" \
    node --test "$tests/clipboard.e2e.mjs" "$tests/files.e2e.mjs" "$tests/view-state.e2e.mjs" \
    "$tests/demos.e2e.mjs"
done

if [ ${#failed[@]} -gt 0 ]; then
  printf 'web e2e: FAILED: %s\n' "${failed[@]}"
  exit 1
fi
echo "web e2e: ok"
