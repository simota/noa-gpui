#!/usr/bin/env bash
# run_exec.sh <run_id> <cond> <task> : one fresh executor run in the sandbox.
set -uo pipefail
id=$1; cond=$2; task=$3
SP=/tmp/claude-0/s/337242865721/scratchpad; R=$SP/exp; X=$SP/exec/runs/$id; O=$R/runs/$id
export BASE_TARGET=$SP/exec/base-target
rm -rf "$X"; mkdir -p "$X/home" "$X/up" "$X/wk" "$O"
cp -a "$SP/exec/snap/$cond-$task/noa-gpui" "$X/noa-gpui"
printf '[user]\n\tname = executor\n\temail = executor@example.invalid\n' > "$X/home/.gitconfig"
spec=$(cat "$R/prereg/task_$task.txt")
start=$(date +%s)
cd /root
timeout --signal=TERM 50m "$R/bin/sandbox.sh" "$X/noa-gpui" "$X/home" "overlay:$X/up:$X/wk" -- \
  claude -p "$spec" --model claude-sonnet-5-5 --output-format stream-json --verbose \
  --max-turns 150 --permission-mode acceptEdits --allowedTools "Bash Read Edit Write Grep Glob" \
  < /dev/null > "$O/transcript.jsonl" 2> "$O/stderr.log"
rc=$?
end=$(date +%s)
cd "$X/noa-gpui" && git add -A . && git diff --cached --binary HEAD -- . ':(exclude)target' > "$O/submission.diff"
git diff --cached --stat HEAD > "$O/diffstat.txt"
printf '{"run_id":"%s","cond":"%s","task":"%s","rc":%d,"seconds":%d}\n' "$id" "$cond" "$task" "$rc" "$((end-start))" > "$O/meta.json"
rm -rf "$X"
