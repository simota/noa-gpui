#!/usr/bin/env bash
# run_exec.sh <run_id> <cond> : one fresh executor run in the sandbox.
set -uo pipefail
id=$1; cond=$2; R=/root/agent-audit; X=/exec/runs/$id; O=$R/runs/$id
rm -rf "$X"; mkdir -p "$X/home" "$X/up" "$X/wk" "$O"
cp -a /exec/snap/$cond/noa-gpui "$X/noa-gpui"
printf '[user]\n\tname = executor\n\temail = executor@example.invalid\n' > "$X/home/.gitconfig"
task=$(cat $R/prereg/task.md)
start=$(date +%s)
cd /root
timeout --signal=TERM 50m "$R/bin/sandbox.sh" "$X/noa-gpui" "$X/home" "overlay:$X/up:$X/wk" -- \
  claude -p "$task" --model claude-sonnet-5-5 --output-format stream-json --verbose \
  --max-turns 120 --dangerously-skip-permissions < /dev/null > "$O/transcript.jsonl" 2> "$O/stderr.log"
rc=$?
end=$(date +%s)
cd "$X/noa-gpui" && git add -A . && git diff --cached --binary "$(git rev-list --max-parents=0 HEAD)" -- . ':(exclude)target' > "$O/submission.diff"
git diff --cached --stat "$(git rev-list --max-parents=0 HEAD)" > "$O/diffstat.txt"
printf '{"run_id":"%s","cond":"%s","rc":%d,"seconds":%d}\n' "$id" "$cond" "$rc" "$((end-start))" > "$O/meta.json"
rm -rf "$X/up" "$X/wk"
