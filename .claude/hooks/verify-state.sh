#!/usr/bin/env bash
# SessionStart hook (.claude/settings.json), after a resume or a compaction: states in a
# line whether the last ./scripts/verify.sh run (.verify/status.json) covers the files as
# they are now, so a summary does not carry an old result forward as current.
set -uo pipefail
cat >/dev/null
cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}" || exit 0

changed=$(git status --porcelain --untracked-files=all | cut -c4-)
[ -z "$changed" ] && exit 0

fingerprint() {
  local index
  index=$(mktemp)
  cp "$(git rev-parse --git-path index)" "$index" 2>/dev/null
  GIT_INDEX_FILE=$index git add -A . 2>/dev/null && GIT_INDEX_FILE=$index git write-tree
  rm -f "$index"
}

status=.verify/status.json
if [ ! -f "$status" ]; then
  state="./scripts/verify.sh has not run on the changed files."
elif [ "$(jq -r .tree "$status")" != "$(fingerprint)" ]; then
  state="Files changed after the last ./scripts/verify.sh run ($(jq -r .finished "$status")), so its result says nothing about them."
elif [ "$(jq -r .result "$status")" != ok ]; then
  state="The last ./scripts/verify.sh run, on the files as they are now, failed: $(jq -r '[.checks | to_entries[] | select(.value == "failed") | .key] | join(", ")' "$status"). Details in .verify/<check>.log."
else
  state="The last ./scripts/verify.sh run passed on the files as they are now."
fi

# AGENTS.md: a person approves these before they change.
protected=$(grep -E '^(Cargo\.toml|Cargo\.lock|scripts/verify\.sh|\.github/)' <<<"$changed" | tr '\n' ' ' | sed 's/ *$//')
needs=""
[ -n "$protected" ] && needs=" Changed files that need a person's approval (AGENTS.md): $protected."
jq -n --arg c "Verification state: $state$needs" \
  '{hookSpecificOutput: {hookEventName: "SessionStart", additionalContext: $c}}'
