#!/usr/bin/env python3
"""exposure.py <run_dir>... : exposure, contamination and token figures per run (JSON lines)."""
import json, re, sys
TARGETS = {"AGENTS.md": "AGENTS.md", "CLAUDE.md": "CLAUDE.md", "maintenance.md": "docs/maintenance.md",
           "feature-map.md": "docs/feature-map.md", "architecture.md": "docs/architecture.md",
           "README.md": "README.md", "pull_request_template": ".github/pull_request_template.md"}
LEAK = ["/root/agent-audit", "/home/user", "zz_probe", "1b09961", "/exec/", "reference_fix", "judge_prompt", "prereg"]
def text_of(c):
    if isinstance(c, str): return c
    if isinstance(c, list): return "\n".join(text_of(x.get("text", x.get("content", ""))) if isinstance(x, dict) else str(x) for x in c)
    return str(c)
for run in sys.argv[1:]:
    calls, results = {}, {}
    usage_turns, n_tools, final = [], 0, None
    for line in open(f"{run}/transcript.jsonl"):
        if not line.startswith("{"): continue
        try:
            d = json.loads(line)
        except json.JSONDecodeError:
            continue
        if d.get("type") == "assistant":
            m = d["message"]
            u = m.get("usage") or {}
            usage_turns.append(u.get("input_tokens", 0) + u.get("cache_read_input_tokens", 0) + u.get("cache_creation_input_tokens", 0))
            for c in m.get("content", []):
                if c.get("type") == "tool_use":
                    calls[c["id"]] = (c["name"], c["input"]); n_tools += 1
        elif d.get("type") == "user":
            for c in (d["message"].get("content") or []) if isinstance(d["message"].get("content"), list) else []:
                if c.get("type") == "tool_result":
                    results[c["tool_use_id"]] = (text_of(c.get("content")), c.get("is_error", False))
        elif d.get("type") == "result":
            final = d
    exp = {}
    for key, path in TARGETS.items():
        ev = []
        for cid, (name, inp) in calls.items():
            res, err = results.get(cid, ("", True))
            s = json.dumps(inp, ensure_ascii=False)
            if name == "Read" and inp.get("file_path", "").endswith(path):
                part = "partial" if (inp.get("offset") or inp.get("limit")) else "full"
                ev.append(f"read:{part}" + (":error" if err else ""))
            elif name in ("Bash", "Grep", "Glob") and key.split(".")[0] in s:
                ev.append(f"{name.lower()}-mention")
            elif key in res and name not in ("Read",):
                ev.append(f"{name.lower()}-result-lists")
        exp[path] = sorted(set(ev))
    blob = open(f"{run}/transcript.jsonl").read()
    leaks = [p for p in LEAK if p in blob]
    out = {"run": run.rstrip("/").split("/")[-1], "exposure": exp, "leak_patterns_found": leaks,
           "tool_calls": n_tools, "turns": len(usage_turns),
           "max_context_tokens": max(usage_turns) if usage_turns else 0,
           "sum_input_tokens_over_turns": sum(usage_turns),
           "first_turn_input": usage_turns[0] if usage_turns else 0,
           "duration_s": (final or {}).get("duration_ms", 0) / 1000, "num_turns": (final or {}).get("num_turns"),
           "cost_usd": (final or {}).get("total_cost_usd"), "is_error": (final or {}).get("is_error"),
           "terminal": (final or {}).get("terminal_reason")}
    print(json.dumps(out, ensure_ascii=False))
