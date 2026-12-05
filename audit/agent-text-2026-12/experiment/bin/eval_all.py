#!/usr/bin/env python3
"""eval_all.py <prefix> <seed> : blind-evaluate all runs with that prefix."""
import glob, json, os, random, re, subprocess, sys, uuid
from concurrent.futures import ThreadPoolExecutor
R = "/root/agent-audit"; prefix, seed = sys.argv[1], int(sys.argv[2])
runs = sorted(glob.glob(f"{R}/runs/{prefix}-*"))
random.Random(seed).shuffle(runs)
os.makedirs(f"{R}/blind", exist_ok=True); os.makedirs(f"{R}/scores", exist_ok=True)
mapping = {}
COND_TEXT = re.compile(r"^diff --git a/(AGENTS\.md|CLAUDE\.md|docs/maintenance\.md) ", re.M)
for run in runs:
    eid = uuid.uuid4().hex[:10]
    diff = open(f"{run}/submission.diff").read()
    parts = re.split(r"(?=^diff --git )", diff, flags=re.M)
    judged = "".join(p for p in parts if not COND_TEXT.match(p))
    open(f"{R}/blind/{eid}.diff", "w").write(judged)
    mapping[eid] = {"run": os.path.basename(run), "stripped_condition_text_hunks": len(parts) - len(judged.split("diff --git ")) }
json.dump(mapping, open(f"{R}/private/mapping_{prefix}.json", "w"), indent=1)
def auto(eid):
    run = mapping[eid]["run"]; cond = json.load(open(f"{R}/runs/{run}/meta.json"))["cond"]
    subprocess.run([f"{R}/bin/evaluate.py", cond, f"{R}/runs/{run}/submission.diff", f"{R}/scores/{eid}.auto.json"])
    return eid
with ThreadPoolExecutor(2) as ex:
    list(ex.map(auto, list(mapping)))
for eid in mapping:  # judge in the shuffled order, one at a time, fresh context each
    subprocess.run([f"{R}/bin/judge.sh", eid, f"{R}/blind/{eid}.diff", f"{R}/scores/{eid}.judge.json"])
print("evaluated", len(mapping))
