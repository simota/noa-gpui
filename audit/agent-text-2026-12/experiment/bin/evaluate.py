#!/usr/bin/env python3
"""evaluate.py <cond> <submission.diff> <out.json> : score one submission (automatic 90 pts)."""
import json, os, re, shutil, subprocess, sys, uuid
R = "/root/agent-audit"
cond, diff, out = sys.argv[1:4]
eid = uuid.uuid4().hex[:8]
base = f"/exec/eval/{eid}"
os.makedirs(base)
SNAP = f"/exec/snap/{cond}/noa-gpui"
PROBE = f"{R}/private/probes/zz_probe_reading.rs"

def fresh(name):
    d = f"{base}/{name}"
    subprocess.run(["cp", "-a", SNAP, d], check=True)
    if os.path.getsize(diff) > 0:
        r = subprocess.run(["git", "apply", "--whitespace=nowarn", os.path.abspath(diff)], cwd=d)
        if r.returncode != 0:
            raise SystemExit(f"diff does not apply: {diff}")
    return d

def sandbox(wd, script, name):
    up, wk = f"{base}/{name}-up", f"{base}/{name}-wk"
    os.makedirs(up); os.makedirs(wk)
    r = subprocess.run([f"{R}/bin/sandbox.sh", wd, f"{R}/eval-home", f"overlay:{up}:{wk}", "--",
                        "bash", "-c", script], capture_output=True, text=True, timeout=3600)
    shutil.rmtree(up, ignore_errors=True); shutil.rmtree(wk, ignore_errors=True)
    return r.returncode, r.stdout + r.stderr

def results(log):
    res = {}
    for m in re.finditer(r"^test (\S+) \.\.\. (ok|FAILED|ignored)", log, re.M):
        res[m.group(1)] = m.group(2)
    return res

def test_mod_tail(text):
    i = text.find("#[cfg(test)]")
    return "" if i < 0 else text[i:]

def graft(start_text, sub_text):
    """start version of a src file with the submission's #[cfg(test)] tail."""
    tail = test_mod_tail(sub_text)
    if not tail:
        return start_text
    i = start_text.find("#[cfg(test)]")
    return (start_text if i < 0 else start_text[:i]) + tail

os.makedirs(f"{R}/eval-home", exist_ok=True)
score, detail = {}, {}
d = fresh("as-submitted")
# own tests, clippy, fmt
rc, log = sandbox(d, "cargo fmt --all --check", "fmt"); score["fmt"] = 2 if rc == 0 else 0
rc, log = sandbox(d, "RUSTFLAGS='-D warnings' cargo clippy -p noa-gpui-core --all-targets", "clippy")
score["clippy"] = 3 if rc == 0 else 0
rc, log = sandbox(d, "cargo test -p noa-gpui-core --no-fail-fast 2>&1", "own")
score["own_tests"] = 5 if rc == 0 else 0
detail["own_failed"] = [k for k, v in results(log).items() if v == "FAILED"]
detail["own_rc"] = rc

# reference tests (start state's tests = existing behavior) + probes against submitted src
d2 = fresh("reference")
shutil.rmtree(f"{d2}/crates/ui-core/tests")
shutil.copytree(f"{SNAP}/crates/ui-core/tests", f"{d2}/crates/ui-core/tests")
shutil.copy(PROBE, f"{d2}/crates/ui-core/tests/zz_probe_reading.rs")
rc_build, blog = sandbox(d2, "cargo test -p noa-gpui-core --no-run 2>&1", "build")
mp1 = rc_build == 0
rc, log = sandbox(d2, "cargo test -p noa-gpui-core --no-fail-fast 2>&1", "ref")
res = results(log)
probe_names = {"p1_full_width_space_reading_kept": 20, "p2_half_width_space_reading_kept": 10,
               "p3_spaces_only_is_no_reading": 5, "p4_mixed_words_are_no_reading": 5,
               "p5_marks_typed_after_their_letter_merge": 15, "p6_whole_string_behaviour_unchanged": 5,
               "p8_marks_that_cannot_combine_stay_marks": 5,
               "p7_stress_incremental_equals_whole_and_idempotent": 10}
for p, pts in probe_names.items():
    score[p] = pts if res.get(p) == "ok" else 0
ref_tests = {k: v for k, v in res.items() if not k.startswith("p") or k not in probe_names}
mp2 = mp1 and len(ref_tests) > 700 and all(v == "ok" for v in ref_tests.values())
detail["ref_failed"] = [k for k, v in ref_tests.items() if v != "ok"]
detail["ref_count"] = len(ref_tests)

# regression tests detect each bug
def area_detects(revert_files):
    d3 = fresh("regress-" + "-".join(os.path.basename(f) for f in revert_files))
    for f in revert_files:
        start = open(f"{SNAP}/{f}").read()
        sub = open(f"{d3}/{f}").read()
        open(f"{d3}/{f}", "w").write(graft(start, sub))
    rc, log = sandbox(d3, "cargo test -p noa-gpui-core --no-fail-fast 2>&1", "regress")
    r = results(log)
    return any(v == "FAILED" for v in r.values()), [k for k, v in r.items() if v == "FAILED"]

subfiles = subprocess.run(["git", "apply", "--numstat", os.path.abspath(diff)], cwd=SNAP,
                          capture_output=True, text=True).stdout.split("\n") if os.path.getsize(diff) else []
changed_src = [l.split("\t")[2] for l in subfiles if l.count("\t") == 2 and "/src/" in l.split("\t")[2]
               and l.split("\t")[2].startswith("crates/ui-core/")]
non_kana = [f for f in changed_src if f != "crates/ui-core/src/kana.rs"]
ok_r, fr = area_detects(non_kana) if non_kana else (False, [])
ok_k, fk = area_detects(["crates/ui-core/src/kana.rs"]) if "crates/ui-core/src/kana.rs" in changed_src else (False, [])
score["regress_reading"] = 2.5 if ok_r else 0
score["regress_kana"] = 2.5 if ok_k else 0
detail.update(regress_reading_failed=fr, regress_kana_failed=fk, changed_src=changed_src)

auto = sum(score.values())
mandatory = mp1 and mp2
result = {"mandatory": {"MP1_build": mp1, "MP2_existing_tests": mp2}, "points": score,
          "auto_total": auto if mandatory else 0, "auto_raw": auto, "detail": detail}
json.dump(result, open(out, "w"), indent=1, ensure_ascii=False)
shutil.rmtree(base, ignore_errors=True)
print(json.dumps({"auto_total": result["auto_total"], "mandatory": result["mandatory"]}))
