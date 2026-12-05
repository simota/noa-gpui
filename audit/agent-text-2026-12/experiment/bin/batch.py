#!/usr/bin/env python3
"""batch.py <prefix> <cond:rep,...> : run executors 3 at a time in the given order."""
import subprocess, sys
from concurrent.futures import ThreadPoolExecutor
prefix, spec = sys.argv[1], sys.argv[2]
jobs = [(f"{prefix}-{i+1:02d}", s.split(":")[0]) for i, s in enumerate(spec.split(","))]
def go(j):
    rid, cond = j
    subprocess.run(["/root/agent-audit/bin/run_exec.sh", rid, cond])
    return rid
with ThreadPoolExecutor(1) as ex:
    for rid in ex.map(go, jobs):
        print("done", rid, flush=True)
