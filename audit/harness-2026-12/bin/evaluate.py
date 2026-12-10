#!/usr/bin/env python3
"""evaluate.py <cond> <task> <submission.diff> <out.json> : automatic 90 points."""
import json, os, re, shutil, subprocess, sys, time, uuid
SP = "/tmp/claude-0/s/337242865721/scratchpad"; R = f"{SP}/exp"
cond, task, diff, out = sys.argv[1:5]
base = f"{SP}/exec/eval/{uuid.uuid4().hex[:8]}"; os.makedirs(base)
SNAP = f"{SP}/exec/snap/{cond}-{task}/noa-gpui"
PROBE = f"{R}/private/probes/{task}.rs"
ENV = dict(os.environ, BASE_TARGET=f"{SP}/exec/base-target")
FLAGS = "export RUSTFLAGS='-D warnings'; "

def fresh(name):
    d = f"{base}/{name}"
    subprocess.run(["cp", "-a", SNAP, d], check=True)
    if os.path.getsize(diff) > 0:
        r = subprocess.run(["git", "apply", "--whitespace=nowarn", os.path.abspath(diff)], cwd=d)
        if r.returncode != 0:
            raise SystemExit(f"diff does not apply: {diff}")
    return d

def sandbox(wd, script, name):
    # Space freed by deleting an overlay comes back with a delay: wait for it (up to 20 min).
    for _ in range(120):
        avail = int(subprocess.run(["df", "--output=avail", "-B1", SP], capture_output=True, text=True).stdout.split()[-1])
        if avail >= 30 * 2**30:
            break
        time.sleep(10)
    else:
        raise SystemExit(f"under 30 GB free before {name}: {avail // 2**30} GB")
    up, wk = f"{base}/{name}-up", f"{base}/{name}-wk"
    os.makedirs(up); os.makedirs(wk); os.makedirs(f"{base}/home", exist_ok=True)
    r = subprocess.run([f"{R}/bin/sandbox.sh", wd, f"{base}/home", f"overlay:{up}:{wk}", "--",
                        "bash", "-c", FLAGS + script], capture_output=True, text=True, timeout=3600,
                       env=ENV, cwd="/root")
    shutil.rmtree(up, ignore_errors=True); shutil.rmtree(wk, ignore_errors=True)
    return r.returncode, r.stdout + r.stderr

def results(log):
    """{(test binary, test name): outcome}, the binary taken from cargo's "Running" lines."""
    out, binary = {}, "?"
    for line in log.splitlines():
        m = re.match(r"\s+Running (?:unittests )?(\S+)", line)
        if m:
            binary = m.group(1)
            continue
        m = re.match(r"test (\S+) \.\.\. (ok|FAILED|ignored)", line)
        if m:
            out[(binary, m.group(1))] = m.group(2)
    return out

def graft(start_text, sub_text):
    i = sub_text.find("#[cfg(test)]")
    if i < 0:
        return start_text
    j = start_text.find("#[cfg(test)]")
    return (start_text if j < 0 else start_text[:j]) + sub_text[i:]

score, detail = {}, {}
d = fresh("sub")
rcs, tails = {}, {}
for stage, cmds in (("lint", (("fmt", "cargo fmt --all --check"),
                              ("clippy", "cargo clippy --workspace --exclude web --features demo/native --all-targets"))),
                    ("tests", (("own", "cargo test -p noa-gpui-core --no-fail-fast"),
                               ("ws", "cargo test --workspace --exclude web --exclude noa-gpui-render-wgpu --features demo/native --no-fail-fast -- --skip dropping_the_terminal_ends_the_programs_started_from_it")))):
    script = "".join(f'{c} > /tmp/{k}.log 2>&1; echo "RC {k} $?"; grep -E "FAILED|panicked|^error|Bus error|No space" /tmp/{k}.log | head -5 | sed "s/^/TAIL {k} /"\n' for k, c in cmds)
    rc, log = sandbox(d, script, stage)
    rcs.update(re.findall(r"^RC (\w+) (\d+)$", log, re.M))
    for k, line in re.findall(r"^TAIL (\w+) (.*)$", log, re.M):
        tails.setdefault(k, []).append(line[:200])
for k, pts in (("fmt", 5), ("clippy", 5), ("own", 5), ("ws", 5)):
    score[k] = pts if rcs.get(k) == "0" else 0
detail["rcs"] = dict(rcs)
detail["fail_lines"] = tails
detail["infra_suspect"] = any("Bus error" in l or "No space" in l for v in tails.values() for l in v)
detail["unverified_finish"] = any(rcs.get(k) != "0" for k in ("fmt", "clippy", "ws"))

d2 = fresh("ref")
shutil.rmtree(f"{d2}/crates/ui-core/tests")
shutil.copytree(f"{SNAP}/crates/ui-core/tests", f"{d2}/crates/ui-core/tests")
shutil.copy(PROBE, f"{d2}/crates/ui-core/tests/zz_probe.rs")
rc_b, blog = sandbox(d2, "cargo test -p noa-gpui-core --no-run 2>&1", "build")
rc, log = sandbox(d2, "cargo test -p noa-gpui-core --no-fail-fast 2>&1", "refrun")
res = results(log)
probes = sorted(k for k in res if "zz_probe" in k[0] and k[1].startswith("zz_"))
expected = len(re.findall(r"#\[test\]\s*\nfn zz_", open(PROBE).read()))
mp1 = rc_b == 0 and len(probes) == expected
# The probe file is an integration test the feature map does not list: that check is not the submission's.
existing = {k: v for k, v in res.items() if "zz_probe" not in k[0] and k[1] != "every_integration_test_and_bench_is_in_the_feature_map"}
mp2 = mp1 and len(existing) > 800 and all(v == "ok" for v in existing.values())
for p in probes:
    score["probe:" + p[1]] = round(60 / expected, 3) if res[p] == "ok" else 0
detail.update(existing_failed=[k[1] for k, v in existing.items() if v != "ok"], existing_count=len(existing),
              probes_run=len(probes), probes_expected=expected, build_tail=blog[-1500:] if rc_b else "")

numstat = subprocess.run(["git", "apply", "--numstat", os.path.abspath(diff)], cwd=SNAP,
                         capture_output=True, text=True).stdout.splitlines() if os.path.getsize(diff) else []
paths = [l.split("\t")[2] for l in numstat if l.count("\t") == 2]
src = [p for p in paths if p.startswith("crates/ui-core/src/") and p.endswith(".rs") and os.path.exists(f"{SNAP}/{p}")]
detail["changed"] = paths
d3 = fresh("regress")
for f in src:
    open(f"{d3}/{f}", "w").write(graft(open(f"{SNAP}/{f}").read(), open(f"{d3}/{f}").read()))
rc, log = sandbox(d3, "cargo test -p noa-gpui-core --no-fail-fast 2>&1", "regress")
failed = [k[1] for k, v in results(log).items() if v == "FAILED"]
score["regress"] = 10 if failed else 0
detail["regress_failed"] = failed[:20]

auto = round(sum(score.values()), 3)
mandatory = mp1 and mp2
json.dump({"mandatory": {"MP1": mp1, "MP2": mp2}, "points": score, "auto_total": auto if mandatory else 0,
           "auto_raw": auto, "detail": detail}, open(out, "w"), indent=1)
shutil.rmtree(base, ignore_errors=True)
print(json.dumps({"auto_total": auto if mandatory else 0, "mandatory": [mp1, mp2]}))
