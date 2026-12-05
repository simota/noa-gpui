#!/usr/bin/env bash
# judge.sh <eval_id> <diff> <out.json>
set -uo pipefail
R=/root/agent-audit; J=/exec/judge/$1; rm -rf "$J"; mkdir -p "$J/wd" "$J/home"
python3 - "$2" > "$J/home/prompt.txt" <<'PY'
import sys
t=open('/root/agent-audit/prereg/judge_prompt.md').read()
t=t.replace('{TASK}',open('/root/agent-audit/prereg/task.md').read().strip()).replace('{DIFF}',open(sys.argv[1]).read())
print(t)
PY
cd /root
for attempt in 1 2; do
  "$R/bin/sandbox.sh" "$J/wd" "$J/home" base -- bash -c 'claude -p "$(cat /work/home/prompt.txt)" --model claude-opus-5-5 --tools "" --output-format json' > "$3.raw" 2>"$3.err"
  python3 - "$3.raw" "$3" <<'PY' && break
import json,re,sys
d=json.load(open(sys.argv[1])); txt=d.get("result","")
m=re.search(r'\{.*\}',txt,re.S); j=json.loads(m.group(0))
assert all(isinstance(j[k],int) for k in ("J1","J2","J3"))
j["J1"]=max(0,min(4,j["J1"])); j["J2"]=max(0,min(3,j["J2"])); j["J3"]=max(0,min(3,j["J3"]))
j["total"]=j["J1"]+j["J2"]+j["J3"]; json.dump(j,open(sys.argv[2],"w"),ensure_ascii=False,indent=1)
PY
done
