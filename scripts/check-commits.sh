#!/usr/bin/env bash
# Commit subjects on this branch follow Conventional Commits, scoped by a crate name:
#   type(scope): summary      type: feat fix docs refactor perf test build ci chore style revert
#   scope (optional): noa-gpui-{scene,text,layout,core,render-wgpu,platform}, demo, desktop, web
# Checks the commits after the merge base with $VERIFY_BASE (default origin/main), merges
# left out. Exit 1 names each subject that does not match; it also fails when the base
# cannot be found (a shallow clone), so a missing history is never taken as a pass.
set -uo pipefail
cd "$(dirname "$0")/.."
base=${VERIFY_BASE:-origin/main}
if ! merge_base=$(git merge-base "$base" HEAD 2>/dev/null); then
  echo "check-commits: no merge base with $base (fetch it, or set VERIFY_BASE)" >&2
  exit 1
fi
pattern='^(feat|fix|docs|refactor|perf|test|build|ci|chore|style|revert)(\((noa-gpui-(scene|text|layout|core|render-wgpu|platform)|demo|desktop|web)\))?!?: [^ ].*'
bad=0
while IFS= read -r subject; do
  if ! [[ $subject =~ $pattern ]]; then
    echo "check-commits: not type(scope): summary: $subject" >&2
    bad=1
  fi
done < <(git log --no-merges --format=%s "$merge_base..HEAD")
exit $bad
