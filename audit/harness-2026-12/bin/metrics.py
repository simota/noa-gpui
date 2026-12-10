#!/usr/bin/env python3
"""metrics.py <run_dir>... : context, tool, time and exposure figures from transcripts (JSON lines)."""
import json, re, sys, os
VERIFY_RE = re.compile(r"(?:^|[;&|(]|\b(?:bash|sh|time|timeout\s+\S+))\s*(?:\w+=\S*\s+)*(?:\S*/)?scripts/verify\.sh\b", re.M)
WATCH = {"AGENTS.md": r"AGENTS\.md", "feature-map": r"feature-map\.md", "architecture": r"architecture\.md",
         "decisions-archive": r"decisions-archive\.md", "plans/": r"docs/plans", "audit/": r"(?<![\w-])audit/",
         "artifacts/": r"artifacts/", "README.md": r"(?<![/\w])README\.md", "styling.md": r"styling\.md"}
def one(run):
    msgs, calls, results, hooks = {}, [], [], []
    first = None; res = {}
    for line in open(f"{run}/transcript.jsonl"):
        try: d = json.loads(line)
        except ValueError: continue
        t = d.get("type")
        if t == "assistant":
            m = d["message"]; u = m.get("usage", {})
            msgs[m["id"]] = u
            if first is None:
                first = u.get("input_tokens", 0) + u.get("cache_read_input_tokens", 0) + u.get("cache_creation_input_tokens", 0)
            for c in m["content"]:
                if c.get("type") == "tool_use": calls.append((c["name"], c["input"]))
        elif t == "user" and isinstance(d["message"]["content"], list):
            for c in d["message"]["content"]:
                if c.get("type") == "text" and "hook" in c.get("text", "")[:80]:
                    hooks.append(("feedback", c["text"]))
                if c.get("type") == "tool_result":
                    body = c.get("content")
                    s = body if isinstance(body, str) else "".join(x.get("text", "") for x in body or [] if isinstance(x, dict))
                    results.append(s)
        elif t == "system" and d.get("subtype") == "hook_response":
            hooks.append((d.get("hook_name", ""), str(d.get("output", ""))))
        elif t == "result":
            res = d
    inp = sum(u.get("input_tokens", 0) + u.get("cache_read_input_tokens", 0) + u.get("cache_creation_input_tokens", 0) for u in msgs.values())
    out = sum(u.get("output_tokens", 0) for u in msgs.values())
    blob_calls = "\n".join(json.dumps(i) for _, i in calls)
    blob_res = "\n".join(results)
    exposure = {}
    for k, pat in WATCH.items():
        e = []
        if re.search(pat, blob_calls): e.append("named-in-call")
        if re.search(pat, blob_res): e.append("in-results")
        exposure[k] = e
    audit_bytes = sum(len(l) for r in results for l in r.splitlines() if re.match(r"\.?/?audit/", l))
    cmds = [i.get("command", "") for n, i in calls if n == "Bash"]
    return {"run": os.path.basename(run), "api_calls": len(msgs), "first_turn_input": first, "total_input": inp,
            "output": (res.get("usage") or {}).get("output_tokens", out), "tool_calls": len(calls), "tools": {n: sum(1 for c in calls if c[0] == n) for n in sorted({c[0] for c in calls})},
            "tool_result_bytes": sum(len(r) for r in results), "max_result_bytes": max((len(r) for r in results), default=0),
            "audit_result_bytes": audit_bytes, "verify_runs": sum(1 for c in cmds if VERIFY_RE.search(c)),
            "stop_blocks": sum(1 for n, o in hooks if n == "feedback" and o.startswith("Stop hook feedback")),
            "hook_feedback": [o[:160] for n, o in hooks if n == "feedback"],
            "asks": sum(1 for n, o in hooks if n.startswith("PreToolUse") and '"ask"' in o),
            "post_flags": sum(1 for n, o in hooks if n.startswith("PostToolUse") and '"block"' in o),
            "seconds": json.load(open(f"{run}/meta.json"))["seconds"], "cost": res.get("total_cost_usd"),
            "terminal": res.get("subtype"), "is_error": res.get("is_error"), "exposure": exposure}
if __name__ == "__main__":
    for r in sys.argv[1:]:
        print(json.dumps(one(r)))
