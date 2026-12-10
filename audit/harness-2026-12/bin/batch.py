#!/usr/bin/env python3
"""batch.py <id_prefix> <par> <cond:task,...> : run executors <par> at a time in order."""
import subprocess, sys
from concurrent.futures import ThreadPoolExecutor
B = "/tmp/claude-0/s/337242865721/scratchpad/exp/bin"
prefix, par, spec = sys.argv[1], int(sys.argv[2]), sys.argv[3]
jobs = [(f"{prefix}-{i+1:02d}", *s.split(":")) for i, s in enumerate(spec.split(","))]
def go(j):
    subprocess.run([f"{B}/run_exec.sh", *j]); print("done", *j, flush=True)
with ThreadPoolExecutor(par) as ex:
    list(ex.map(go, jobs))
