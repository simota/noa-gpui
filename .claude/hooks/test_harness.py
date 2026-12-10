#!/usr/bin/env python3
"""Self-test of harness.py on a throwaway repository: each rule passes what it should
and catches what it is for. Run by crates/ui-core/tests/conventions.rs."""
import json, os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CARGO = '[workspace]\nmembers = ["crates/a"]\n[workspace.package]\nrust-version = "1.90"\n[workspace.dependencies]\nx = "1"\n'
CRATE = '[package]\nname = "a"\n[dependencies]\nx.workspace = true\n'
TESTS = "#[test]\nfn one() {}\n\n#[test]\n#[should_panic]\nfn two() { panic!() }\n"


def sh(repo, *cmd):
    subprocess.run(cmd, cwd=repo, check=True, capture_output=True)


def hook(repo, event, payload):
    p = subprocess.run([sys.executable, os.path.join(repo, ".claude/hooks/harness.py"), event],
                       input=json.dumps({"session_id": "s", **payload}), capture_output=True, text=True)
    assert p.returncode == 0, p.stderr
    return json.loads(p.stdout) if p.stdout.strip() else {}


def asks(out):
    return out.get("hookSpecificOutput", {}).get("permissionDecision") == "ask"


def edit(repo, path, old, new):
    return hook(repo, "pre-tool", {"tool_name": "Edit", "tool_input": {
        "file_path": os.path.join(repo, path), "old_string": old, "new_string": new}})


def write(repo, path, text):
    with open(os.path.join(repo, path), "w") as f:
        f.write(text)


def main():
    repo = tempfile.mkdtemp()
    try:
        os.makedirs(os.path.join(repo, ".claude/hooks"))
        shutil.copy(os.path.join(HERE, "harness.py"), os.path.join(repo, ".claude/hooks"))
        for d in ("crates/a/tests", "scripts", ".github"):
            os.makedirs(os.path.join(repo, d))
        files = {"Cargo.toml": CARGO, "crates/a/Cargo.toml": CRATE, "Cargo.lock": "# lock\n",
                 "scripts/verify.sh": "#!/bin/sh\n", ".github/ci.yml": "on: push\n",
                 "crates/a/tests/t.rs": TESTS, ".gitignore": "/.verify\n"}
        for p, t in files.items():
            write(repo, p, t)
        sh(repo, "git", "init", "-q")
        sh(repo, "git", "add", "-A")
        sh(repo, "git", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "start")
        hook(repo, "session-start", {})

        # Asked before: dependencies, rust-version, verify.sh, .github/, removing a test.
        assert asks(edit(repo, "Cargo.toml", 'x = "1"', 'x = "1"\ny = "2"'))
        assert asks(edit(repo, "Cargo.toml", '"1.90"', '"1.91"'))
        assert asks(edit(repo, "crates/a/Cargo.toml", "x.workspace = true", "x.workspace = true\nz = \"3\""))
        assert asks(hook(repo, "pre-tool", {"tool_name": "Write", "tool_input": {
            "file_path": os.path.join(repo, "Cargo.lock"), "content": "# other\n"}}))
        assert asks(edit(repo, "scripts/verify.sh", "#!/bin/sh", "#!/bin/bash"))
        assert asks(edit(repo, ".github/ci.yml", "push", "pull_request"))
        assert asks(edit(repo, "crates/a/tests/t.rs", "#[test]\n#[should_panic]\nfn two() { panic!() }\n", ""))
        assert asks(hook(repo, "pre-tool", {"tool_name": "Bash", "tool_input": {"command": "cargo add serde"}}))
        # Not asked: other manifest edits, new tests, ordinary commands.
        assert not asks(edit(repo, "Cargo.toml", 'members = ["crates/a"]', 'members = ["a", "b"]'))
        assert not asks(edit(repo, "crates/a/Cargo.toml", "[dependencies]", '[[bench]]\nname = "b"\n[dependencies]'))
        assert not asks(edit(repo, "crates/a/tests/t.rs", "fn one() {}", "fn one() {}\n#[test]\nfn three() {}"))
        assert not asks(hook(repo, "pre-tool", {"tool_name": "Bash", "tool_input": {"command": "cargo test -p a"}}))
        # Rust files outside crates/ and apps/ are not built, so they hold no tests.
        os.makedirs(os.path.join(repo, "notes"))
        write(repo, "notes/probe.rs", TESTS)
        assert not asks(edit(repo, "notes/probe.rs", "#[test]\nfn one() {}\n", ""))
        shutil.rmtree(os.path.join(repo, "notes"))

        # Stop: nothing changed, nothing to verify.
        assert hook(repo, "stop", {}) == {}
        write(repo, "crates/a/tests/t.rs", TESTS + "#[test]\nfn three() {}\n")
        out = hook(repo, "stop", {})
        assert out.get("decision") == "block" and "has not run" in out["reason"], out
        # Reading the script is not running it.
        assert hook(repo, "post-tool", {"tool_name": "Bash", "tool_input": {"command": "cat scripts/verify.sh"},
                                        "tool_response": {"stdout": "verify: ok"}}) == {}
        def bash_verify(last, cmd="./scripts/verify.sh 2>&1 | tail -3", during=None):
            hook(repo, "pre-tool", {"tool_name": "Bash", "tool_input": {"command": cmd}})
            if during:
                during()
            return hook(repo, "post-tool", {"tool_name": "Bash", "tool_input": {"command": cmd},
                                            "tool_response": {"stdout": "== fmt\n" + last}})
        bash_verify("verify: FAILED: test")
        out = hook(repo, "stop", {})
        assert out.get("decision") == "block" and "FAILED: test" in out["reason"], out
        # A pass from a command that also edited files is for a tree it never checked.
        out = bash_verify("verify: ok", "./scripts/verify.sh && echo x >> crates/a/tests/t.rs",
                          lambda: write(repo, "crates/a/tests/t.rs", TESTS + "#[test]\nfn three() {}\n// x\n"))
        assert out.get("decision") == "block" and "same command" in out["reason"], out
        assert hook(repo, "stop", {}).get("decision") == "block"
        bash_verify("verify: ok")
        assert hook(repo, "stop", {}) == {}
        # A later edit makes that result stale and is named. After three refusals in a
        # session it lets go, even if the files keep changing (no endless loop).
        os.remove(os.path.join(repo, ".verify/harness/stop-blocks-s.json"))
        write(repo, "crates/a/tests/t.rs", TESTS + "#[test]\nfn four() {}\n")
        out = hook(repo, "stop", {})
        assert out.get("decision") == "block" and "crates/a/tests/t.rs" in out["reason"], out
        write(repo, "log.txt", "growing")
        assert hook(repo, "stop", {}).get("decision") == "block"
        assert hook(repo, "stop", {}).get("decision") == "block"
        assert "Finished unverified" in hook(repo, "stop", {}).get("systemMessage", "")
        # An unreadable result does not count.
        out = bash_verify("(output cut)")
        assert out.get("decision") == "block" and "not in the output" in out["reason"], out

        # A shell command that changes protected things is flagged once, after it ran.
        run_bash = lambda: hook(repo, "post-tool", {"tool_name": "Bash", "tool_input": {"command": "x"},
                                                    "tool_response": {"stdout": ""}})
        assert run_bash() == {}
        write(repo, "Cargo.lock", "# changed\n")
        out = run_bash()
        assert out.get("decision") == "block" and "Cargo.lock" in out["reason"], out
        assert run_bash() == {}
        # New files count too, not only changes to tracked ones.
        write(repo, ".github/new.yml", "on: push\n")
        out = run_bash()
        assert out.get("decision") == "block" and ".github/new.yml" in out["reason"], out
        os.remove(os.path.join(repo, ".github/new.yml"))
        write(repo, "crates/a/tests/t.rs", "#[test]\nfn one() {}\n")
        out = run_bash()
        assert "two" in out.get("reason", "") and "Cargo.lock" not in out["reason"], out
        # A test moved to another file is not a removal.
        write(repo, "crates/a/tests/u.rs", "#[test]\nfn two() {}\n")
        write(repo, "Cargo.lock", "# lock\n")
        sh(repo, "rm", "-rf", ".verify/harness/drift-seen-s.json")
        assert run_bash() == {}
    finally:
        shutil.rmtree(repo)
    print("harness self-test: ok")


if __name__ == "__main__":
    main()
