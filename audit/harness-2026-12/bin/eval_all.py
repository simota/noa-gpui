#!/usr/bin/env python3
"""eval_all.py <prefix> <seed> : blind-evaluate all runs with that prefix."""
import glob, json, os, random, re, subprocess, sys, uuid
from concurrent.futures import ThreadPoolExecutor
R = "/tmp/claude-0/s/337242865721/scratchpad/exp"; prefix, seed = sys.argv[1], int(sys.argv[2])
runs = sorted(glob.glob(f"{R}/runs/{prefix}-*"))
random.Random(seed).shuffle(runs)
for d in ("blind", "scores"): os.makedirs(f"{R}/{d}", exist_ok=True)
STRIP = re.compile(r"^diff --git a/(AGENTS\.md|CLAUDE\.md|\.claude/\S+|audit/\S+|docs/plans/roa-regressions\.md|artifacts/\S+) ", re.M)
mapping = {}
for run in runs:
    eid = uuid.uuid4().hex[:10]
    parts = re.split(r"(?=^diff --git )", open(f"{run}/submission.diff").read(), flags=re.M)
    open(f"{R}/blind/{eid}.diff", "w").write("".join(p for p in parts if not STRIP.match(p)))
    meta = json.load(open(f"{run}/meta.json"))
    mapping[eid] = {"run": os.path.basename(run), "cond": meta["cond"], "task": meta["task"]}
json.dump(mapping, open(f"{R}/private/mapping_{prefix}.json", "w"), indent=1)
def auto(eid):
    m = mapping[eid]
    subprocess.run([f"{R}/bin/evaluate.py", m["cond"], m["task"], f"{R}/runs/{m['run']}/submission.diff",
                    f"{R}/scores/{eid}.auto.json"])
# automatic scores: auto_only.py, one at a time
for eid in mapping:
    subprocess.run([f"{R}/bin/judge.sh", eid, mapping[eid]["task"], f"{R}/blind/{eid}.diff", f"{R}/scores/{eid}.judge.json"])
print("evaluated", len(mapping))
