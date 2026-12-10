#!/usr/bin/env python3
"""auto_only.py <prefix> : automatic scores for every run in the mapping that has none yet, one at a time."""
import json, os, subprocess, sys, time
R = "/tmp/claude-0/s/337242865721/scratchpad/exp"; prefix = sys.argv[1]
mapping = json.load(open(f"{R}/private/mapping_{prefix}.json"))
for eid, m in mapping.items():
    out = f"{R}/scores/{eid}.auto.json"
    for attempt in range(3):
        if os.path.exists(out): break
        subprocess.run(["rm", "-rf", *[f"/tmp/claude-0/s/337242865721/scratchpad/exec/eval/{d}" for d in os.listdir("/tmp/claude-0/s/337242865721/scratchpad/exec/eval")]])
        p = subprocess.run([f"{R}/bin/evaluate.py", m["cond"], m["task"], f"{R}/runs/{m['run']}/submission.diff", out], capture_output=True, text=True)
        print(eid, m["run"], p.stdout.strip()[-200:], p.stderr.strip()[-200:], flush=True)
        if not os.path.exists(out): time.sleep(60)
