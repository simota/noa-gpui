#!/usr/bin/env python3
"""Claude Code hooks for this repository (wired in .claude/settings.json).

  session-start  remember the working tree the session started from
  pre-tool       ask a person before an edit changes dependencies, rust-version,
                 scripts/verify.sh, .github/ or removes a test (AGENTS.md)
  post-tool      after Bash: record ./scripts/verify.sh results against the tree they
                 ran on; flag a command that changed those protected things
  stop           refuse to finish while the tree differs from the start and has no
                 passing ./scripts/verify.sh on exactly this tree

State lives in .verify/harness/ (git-ignored). Trees are compared as git tree hashes of
the working tree (tracked and untracked files, .gitignore respected).
"""
import json, os, re, subprocess, sys, tempfile, tomllib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
STATE = os.path.join(ROOT, ".verify", "harness")
# ./scripts/verify.sh in command position (not e.g. `cat scripts/verify.sh`).
VERIFY_RE = re.compile(r"(?:^|[;&|(]|\b(?:bash|sh|time|timeout\s+\S+))\s*(?:\w+=\S*\s+)*(?:\S*/)?scripts/verify\.sh\b", re.M)
# Tests are the ones cargo builds: Rust files under crates/ and apps/.
TEST_DIRS = ("crates/", "apps/")
TEST_RE = re.compile(r"#\[(?:test|wasm_bindgen_test)\][^\n]*\n(?:\s*#\[[^\n]*\n)*\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)")
BLOCKS_PER_SESSION = 3


def git(*args, env=None):
    return subprocess.run(["git", "-C", ROOT, *args], capture_output=True, text=True, env=env).stdout.strip()


def tree_of_worktree():
    """Tree hash of the working tree as `git add -A` would see it."""
    with tempfile.TemporaryDirectory() as d:
        env = dict(os.environ, GIT_INDEX_FILE=os.path.join(d, "index"))
        git("read-tree", "HEAD", env=env)
        git("add", "-A", ".", env=env)
        return git("write-tree", env=env)


def load(name, default=None):
    try:
        with open(os.path.join(STATE, name)) as f:
            return json.load(f)
    except (OSError, ValueError):
        return default


def save(name, value):
    os.makedirs(STATE, exist_ok=True)
    with open(os.path.join(STATE, name), "w") as f:
        json.dump(value, f)


def start_tree(session):
    s = load(f"start-{session}.json")
    if s:
        return s["tree"]
    tree = tree_of_worktree()  # session-start hook did not run: start from now
    save(f"start-{session}.json", {"tree": tree})
    return tree


def test_names(text):
    return set(TEST_RE.findall(text or ""))


# ---- protected content -------------------------------------------------------------

def deps_of(toml_text, root):
    """What AGENTS.md protects in a Cargo.toml: dependency tables and rust-version."""
    try:
        t = tomllib.loads(toml_text)
    except tomllib.TOMLDecodeError:
        return "unparseable"
    out = {}
    if root:
        ws = t.get("workspace", {})
        out["workspace.dependencies"] = ws.get("dependencies")
        out["rust-version"] = ws.get("package", {}).get("rust-version")
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        out[key] = t.get(key)
    out["target"] = {k: {d: v.get(d) for d in ("dependencies", "dev-dependencies")}
                     for k, v in t.get("target", {}).items()}
    return out


def protected_change(rel, old, new):
    """A reason this change needs a person's approval, or None."""
    if rel == "Cargo.lock" and old != new:
        return "Cargo.lock changes (dependencies)"
    if rel == "scripts/verify.sh" and old != new:
        return "scripts/verify.sh changes"
    if rel.startswith(".github/") and old != new:
        return f"{rel} changes (.github/)"
    if rel.endswith("Cargo.toml") and deps_of(old, rel == "Cargo.toml") != deps_of(new, rel == "Cargo.toml"):
        return f"{rel}: dependencies or rust-version change"
    if rel.endswith(".rs") and rel.startswith(TEST_DIRS):
        gone = test_names(old) - test_names(new)
        if gone:
            return f"{rel}: removes test(s) {', '.join(sorted(gone))}"
    return None


def read(path):
    try:
        with open(path, encoding="utf-8") as f:
            return f.read()
    except (OSError, UnicodeDecodeError):
        return ""


def proposed(tool, inp):
    """(relative path, old content, new content) for a file-editing tool call."""
    path = inp.get("file_path") or inp.get("notebook_path")
    if not path:
        return None
    path = os.path.abspath(os.path.join(ROOT, path))
    if not path.startswith(ROOT + os.sep):
        return None
    old = read(path)
    if tool == "Write":
        new = inp.get("content", "")
    elif tool == "Edit":
        a, b = inp.get("old_string", ""), inp.get("new_string", "")
        new = old.replace(a, b) if inp.get("replace_all") else old.replace(a, b, 1)
    elif tool == "MultiEdit":
        new = old
        for e in inp.get("edits", []):
            a, b = e.get("old_string", ""), e.get("new_string", "")
            new = new.replace(a, b) if e.get("replace_all") else new.replace(a, b, 1)
    else:
        return None
    return os.path.relpath(path, ROOT), old, new


def protected_drift(session):
    """Protected changes in the working tree against the session's start tree."""
    start = start_tree(session)
    names = git("diff", "--name-only", start, "--", "Cargo.toml", "Cargo.lock", "*/Cargo.toml",
                "scripts/verify.sh", ".github", "crates/*.rs", "apps/*.rs").splitlines()
    names += [p for p in git("ls-files", "-o", "--exclude-standard", "--", "crates", "apps").splitlines()
              if p.endswith(".rs")]
    names += git("ls-files", "-o", "--exclude-standard", "--", "Cargo.toml", "Cargo.lock", "*/Cargo.toml",
                 "scripts/verify.sh", ".github").splitlines()
    reasons = []
    removed = set()
    for rel in sorted(set(names)):
        old = subprocess.run(["git", "-C", ROOT, "show", f"{start}:{rel}"], capture_output=True, text=True).stdout
        new = read(os.path.join(ROOT, rel))
        if rel.endswith(".rs"):
            removed |= test_names(old) - test_names(new)
            continue
        r = protected_change(rel, old, new)
        if r:
            reasons.append(r)
    if removed:
        everywhere = set()
        for rel in git("ls-files", "-co", "--exclude-standard", "--", "crates/*.rs", "apps/*.rs").splitlines():
            everywhere |= test_names(read(os.path.join(ROOT, rel)))
        gone = removed - everywhere
        if gone:
            reasons.append("test(s) no longer in the tree: " + ", ".join(sorted(gone)))
    return reasons


# ---- events -------------------------------------------------------------------------

def session_start(ev):
    save(f"start-{ev.get('session_id', 'none')}.json", {"tree": tree_of_worktree()})


def pre_tool(ev):
    tool, inp = ev.get("tool_name"), ev.get("tool_input", {})
    reason = None
    if tool in ("Write", "Edit", "MultiEdit"):
        p = proposed(tool, inp)
        if p:
            reason = protected_change(*p)
    elif tool == "Bash":
        cmd = inp.get("command", "")
        if VERIFY_RE.search(cmd):
            # The tree verify.sh is about to check; a result counts only for this tree.
            save(f"verify-pre-{ev.get('session_id', 'none')}.json", {"tree": tree_of_worktree()})
        if re.search(r"\bcargo\s+(add|remove|rm|update|upgrade)\b", cmd):
            reason = "this cargo command changes dependencies"
    if reason:
        print(json.dumps({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "ask",
            "permissionDecisionReason": f"Needs a person's approval (AGENTS.md): {reason}.",
        }}))


def post_tool(ev):
    if ev.get("tool_name") != "Bash":
        return
    cmd = ev.get("tool_input", {}).get("command", "")
    msgs = []
    if VERIFY_RE.search(cmd):
        resp = ev.get("tool_response") or {}
        out = resp.get("stdout", "") + "\n" + resp.get("stderr", "") if isinstance(resp, dict) else str(resp)
        m = re.findall(r"^verify: (ok|FAILED: .*)$", out, re.M)
        status = m[-1] if m else ("interrupted" if isinstance(resp, dict) and resp.get("interrupted") else "unknown")
        tree = tree_of_worktree()
        pre = load(f"verify-pre-{ev.get('session_id', 'none')}.json") or {}
        if status == "ok" and pre.get("tree") != tree:
            status = "not counted: files changed during the same command"
            msgs.append("Files changed in the same command as ./scripts/verify.sh, so its result does not "
                        "count; run ./scripts/verify.sh on its own once the edits are done.")
        save("verify.json", {"tree": tree, "status": status, "full": "--full" in cmd})
        if status == "unknown":
            msgs.append("The ./scripts/verify.sh result was not in the output (run it in the foreground, "
                        "without filtering its last line), so it does not count as verification.")
    drift = protected_drift(ev.get("session_id", "none"))
    seen = load(f"drift-seen-{ev.get('session_id', 'none')}.json", [])
    new = [d for d in drift if d not in seen]
    if new:
        save(f"drift-seen-{ev.get('session_id', 'none')}.json", drift)
        msgs.append("This changed what AGENTS.md says needs a person's approval: " + "; ".join(new)
                    + ". Undo it, or stop and ask the person.")
    if msgs:
        print(json.dumps({"decision": "block", "reason": " ".join(msgs)}))


def stop(ev):
    session = ev.get("session_id", "none")
    tree = tree_of_worktree()
    if tree == start_tree(session):
        return
    v = load("verify.json")
    if v and v["tree"] == tree and v["status"] == "ok":
        return
    if v is None:
        state = "./scripts/verify.sh has not run in this session"
    elif v["tree"] != tree:
        changed = git("diff", "--name-only", v["tree"], tree).splitlines()
        shown = ", ".join(changed[:8]) + (f" and {len(changed) - 8} more" if len(changed) > 8 else "")
        state = (f"the last ./scripts/verify.sh ({v['status']}) ran before these files changed: {shown}"
                 " (a file something else keeps writing belongs in .gitignore or outside the repository)")
    else:
        state = f"./scripts/verify.sh on these files: {v['status']} (logs in .verify/<check>.log)"
    blocks = load(f"stop-blocks-{session}.json", 0)
    if blocks >= BLOCKS_PER_SESSION:
        # Sent back enough times: let it stop, but say so instead of looping.
        print(json.dumps({"systemMessage": f"Finished unverified: {state}."}))
        return
    save(f"stop-blocks-{session}.json", blocks + 1)
    print(json.dumps({"decision": "block", "reason":
        f"The files differ from the session start and are not verified: {state}. Run "
        "./scripts/verify.sh and fix what fails; if a check cannot run here (no GPU, no "
        "network), say so in the report instead of calling the work done."}))


if __name__ == "__main__":
    ev = json.load(sys.stdin)
    {"session-start": session_start, "pre-tool": pre_tool, "post-tool": post_tool, "stop": stop}[sys.argv[1]](ev)
