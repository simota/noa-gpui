#!/usr/bin/env bash
# judge.sh <eval_id> <task> <diff> <out.json>
set -uo pipefail
SP=/tmp/claude-0/s/337242865721/scratchpad; R=$SP/exp; J=$SP/exec/judge/$1
rm -rf "$J"; mkdir -p "$J/wd" "$J/home"
python3 - "$2" "$3" > "$J/home/prompt.txt" <<'PY'
import sys
R='/tmp/claude-0/s/337242865721/scratchpad/exp'
t=open(f'{R}/prereg/judge_prompt.md').read()
print(t.replace('{TASK}',open(f'{R}/prereg/task_{sys.argv[1]}.md').read().strip()).replace('{DIFF}',open(sys.argv[2]).read()))
PY
cd /root
for attempt in 1 2; do
  "$R/bin/sandbox.sh" "$J/wd" "$J/home" none -- bash -c 'claude -p "$(cat /work/home/prompt.txt)" --model claude-opus-5-5 --tools "" --output-format json' > "$4.raw" 2>"$4.err"
  python3 - "$4.raw" "$4" <<'PY' && break
import json,re,sys
d=json.load(open(sys.argv[1])); txt=d.get("result","")
j=json.loads(re.search(r'\{.*\}',txt,re.S).group(0))
for k,m in (("J1",4),("J2",3),("J3",3)): j[k]=max(0,min(m,int(j[k])))
j["total"]=j["J1"]+j["J2"]+j["J3"]; json.dump(j,open(sys.argv[2],"w"),ensure_ascii=False,indent=1)
PY
done
rm -rf "$J"
