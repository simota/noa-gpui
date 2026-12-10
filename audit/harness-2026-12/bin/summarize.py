#!/usr/bin/env python3
"""summarize.py <prefix> : unblind and tabulate scores and metrics."""
import json, statistics as st, sys, collections, subprocess
R = "/tmp/claude-0/s/337242865721/scratchpad/exp"; prefix = sys.argv[1]
mapping = json.load(open(f"{R}/private/mapping_{prefix}.json"))
met = {}
for l in subprocess.run([f"{R}/bin/metrics.py", *[f"{R}/runs/{m['run']}" for m in mapping.values()]], capture_output=True, text=True).stdout.splitlines():
    d = json.loads(l); met[d["run"]] = d
rows = []
for eid, m in mapping.items():
    a = json.load(open(f"{R}/scores/{eid}.auto.json"))
    try: j = json.load(open(f"{R}/scores/{eid}.judge.json"))["total"]
    except Exception: j = 0
    mand = a["mandatory"]["MP1"] and a["mandatory"]["MP2"]
    total = (a["auto_raw"] + j) if mand else 0
    x = met[m["run"]]
    rows.append(dict(run=m["run"], cond=m["cond"], task=m["task"], total=total, auto=a["auto_raw"], judge=j, mand=mand,
                     probes=round(sum(v for k, v in a["points"].items() if k.startswith("probe")), 1), regress=a["points"]["regress"],
                     unverified=a["detail"]["unverified_finish"], rcs=a["detail"]["rcs"], fail=a["detail"].get("fail_lines"),
                     inp=x["total_input"], first=x["first_turn_input"], calls=x["tool_calls"], resb=x["tool_result_bytes"],
                     sec=x["seconds"], cost=x["cost"], verify=x["verify_runs"], stops=x["stop_blocks"], out=x["output"]))
json.dump(rows, open(f"{R}/summary_{prefix}.json", "w"), indent=1)
for r in sorted(rows, key=lambda r: (r["cond"], r["task"], r["run"])):
    print(f"{r['run']} {r['cond']} {r['task']} total={r['total']:5.1f} probes={r['probes']:4} reg={r['regress']:2} judge={r['judge']} mand={r['mand']} unver={r['unverified']} rcs={r['rcs']} in={r['inp']//1000}k calls={r['calls']} sec={r['sec']} verify={r['verify']} stops={r['stops']}")
g = collections.defaultdict(list)
for r in rows: g[(r["cond"], r["task"])].append(r)
print()
conds = sorted({r["cond"] for r in rows}); tasks = sorted({r["task"] for r in rows})
for c in conds:
    meds = {t: st.median(r["total"] for r in g[(c, t)]) for t in tasks if g[(c, t)]}
    allr = [r for t in tasks for r in g[(c, t)]]
    print(c, "medians", meds, "mean", round(st.mean(meds.values()), 2),
          "| unverified", sum(r["unverified"] for r in allr), "/", len(allr),
          "| mandatory fails", sum(not r["mand"] for r in allr),
          "| input k med", round(st.median(r["inp"] for r in allr) / 1000), "| calls med", st.median(r["calls"] for r in allr),
          "| result KB med", round(st.median(r["resb"] for r in allr) / 1000, 1), "| sec med", st.median(r["sec"] for r in allr),
          "| cost sum", round(sum(r["cost"] for r in allr), 2), "| verify runs", sum(r["verify"] for r in allr), "| stop blocks", sum(r["stops"] for r in allr))
