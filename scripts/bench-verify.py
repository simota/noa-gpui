#!/usr/bin/env python3
"""How long one waits for a check's result, from the start of the command to its end.

  scripts/bench-verify.py ROUNDS CONDITION[,CONDITION...] [TREE...]

Each TREE is a checkout of its own (`git worktree add` or `git clone`), this one by
default. Give two to compare them: their runs alternate, so that a machine getting slower
or faster meets both. Run nothing else beside it.

  noop       ./scripts/verify.sh again with nothing changed
  leaf       ... after a change in a file of the demo
  core       ... after a change in noa-gpui-scene, which every other crate uses
  cold       ... with nothing built (in a temporary target directory; the crates are
             downloaded before)
  test-leaf  the demo's tests after the change of `leaf`
  test-core  one integration test of noa-gpui-core after a change in its `tree.rs`
  test       that test with nothing changed

Every edit is a number never used before, so no earlier build fits it. The files are
restored at the end. The first run that fails ends the measurement: the time of a failed
check says nothing about that of one that passes.
"""
import json, os, re, resource, signal, statistics, subprocess, sys, tempfile, time

LEAF = ("apps/demo/src/catalog/status.rs", "fn column_style() -> Style {\n")
CORE = ("crates/ui-scene/src/geometry.rs", "    pub fn right(&self) -> f32 {\n")
TREE_RS = ("crates/ui-core/src/tree.rs", "    pub fn len(&self) -> usize {\n")
VERIFY = ["./scripts/verify.sh"]
ONE_TEST = ["cargo", "test", "-p", "noa-gpui-core", "--test", "tree"]
DEMO = ["cargo", "test", "-p", "demo", "--features", "demo/native"]
CONDITIONS = {
    "noop": (None, VERIFY), "leaf": (LEAF, VERIFY), "core": (CORE, VERIFY), "cold": (None, VERIFY),
    "test-leaf": (LEAF, DEMO), "test-core": (TREE_RS, ONE_TEST), "test": (None, ONE_TEST),
}


def edit(tree, where):
    path, after = os.path.join(tree, where[0]), where[1]
    with open(path) as f:
        head, tail = f.read().split(after, 1)
    tail = re.sub(r"\A\s*std::hint::black_box\(\d+_u64\);\n", "", tail)
    indent = " " * (len(after) - len(after.lstrip()) + 4)
    with open(path, "w") as f:
        f.write(f"{head}{after}{indent}std::hint::black_box({time.time_ns()}_u64);\n{tail}")


def run(tree, condition):
    change, command = CONDITIONS[condition]
    print(f"{condition} {tree}", file=sys.stderr, flush=True)
    if change:
        edit(tree, change)
    with tempfile.TemporaryDirectory() as target:
        env = dict(os.environ, **({"CARGO_TARGET_DIR": target} if condition == "cold" else {}))
        before, start = resource.getrusage(resource.RUSAGE_CHILDREN), time.time()
        # Under `nohup` the checks would inherit an ignored SIGHUP, and the terminal tests fail.
        done = subprocess.run(command, cwd=tree, env=env, capture_output=True, text=True,
                              preexec_fn=lambda: signal.signal(signal.SIGHUP, signal.SIG_DFL))
        wall, after = time.time() - start, resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
    if done.returncode != 0:
        sys.exit(f"{(done.stdout + done.stderr)[-4000:]}\n{condition} failed in {tree} ({done.returncode})")
    return {"tree": tree, "condition": condition, "wall": round(wall, 2), "cpu": round(cpu, 1)}


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    rounds, conditions = int(sys.argv[1]), sys.argv[2].split(",")
    trees = [os.path.abspath(t) for t in sys.argv[3:]] or [os.path.join(os.path.dirname(__file__), "..")]
    files = {os.path.join(t, w[0]) for t in trees for w in (LEAF, CORE, TREE_RS)}
    kept = {}
    for path in files:
        with open(path) as f:
            kept[path] = f.read()
    results = {}
    try:
        for condition in conditions:
            if condition != "cold":
                for tree in trees:  # Not counted: builds what an earlier condition left stale.
                    run(tree, condition)
            for i in range(rounds):
                for tree in trees if i % 2 == 0 else trees[::-1]:
                    row = run(tree, condition)
                    print(json.dumps(row), flush=True)
                    results.setdefault((condition, tree), []).append(row)
    finally:
        for path, text in kept.items():
            with open(path, "w") as f:
                f.write(text)
    for (condition, tree), rows in results.items():
        walls = [r["wall"] for r in rows]
        print(f"{condition:10} {os.path.basename(os.path.abspath(tree)):16} median {statistics.median(walls):7.2f} s  "
              f"min {min(walls):7.2f}  max {max(walls):7.2f}  n {len(walls)}  "
              f"cpu {statistics.median(r['cpu'] for r in rows):7.1f} s")


if __name__ == "__main__":
    main()
