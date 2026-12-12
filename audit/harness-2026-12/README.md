# Harness and agent text audit, 2026-12-12

This is a record for people; nothing links to it from AGENTS.md. Base: 08f8d45. It covers what reaches an agent working in this repository, what was cut or moved into checks, and blind trial runs measuring whether each change helped.

- Every text unit an agent can reach, its size before and after, how it reaches the agent, and what happened to it: [inventory.md](inventory.md)
- Raw data (pre-registration and amendments, scripts, task prompts, rubrics, transcripts, diffs, scores): `experiment.tar.xz` at commit 40f0c2c (`git show 40f0c2c:audit/harness-2026-12/experiment.tar.xz | tar -xJ`). It was removed from the tree in the next commit; the reason is the first finding below.

## Final configuration

| Change | Where | Decision |
|---|---|---|
| Delete run records and superseded copies: the previous audit's transcripts and diffs (177 files, 1.68 MB), two stale copies of `site/`, and an implemented plan with 85 stale line references | `audit/agent-text-2026-12/experiment/`, `artifacts/lp/pre-deslop*/`, `docs/plans/roa-regressions.md` | kept |
| Guard against their return: a test fails on any `.jsonl`, `.log`, `.diff` or `.patch` in the tree | `crates/ui-core/tests/conventions.rs` `no_run_records_are_kept_in_the_tree` | kept |
| `verify.sh` records its result against a fingerprint of the working tree and reports `stale` if the tree changed during the run | `scripts/verify.sh` → `.verify/status.json` | kept |
| `verify.sh` prints one line, not the adapter error, when there is no GPU and it falls back to SwiftShader | `scripts/verify.sh` | kept |
| After a resume or compaction, state whether the last verify covers the files as they are now, and list changed files that need approval | `.claude/settings.json` SessionStart(`resume\|compact`) → `.claude/hooks/verify-state.sh` | kept (cost-free unless a session resumes; effect not measured) |
| Stop hook: block a stop once when changes have not been verified (the agent then runs the full `verify.sh`) | (was `.claude/settings.json`) | **withdrawn**: no failing-tree endings, but tasks took 1.49× as long |
| Cheaper Stop hook: the hook itself runs fmt and clippy, and blocks only if one fails | (tried as condition Gs) | **not adopted**: it never fired, and the one failure in its runs was a test regression, which it could not catch |
| AGENTS.md documentation index (4 lines, ~130 tokens in every session) | `AGENTS.md` | **removed**: at most +1 quality with it, below the pre-registered +2 |

## Findings

1. **Search noise came from run records.** Ten pre-registered queries for symbols a task would search for returned 2,197,850 bytes of `grep` output on the base tree. 96.7% of it came from the previous audit's transcripts and diffs, which are copies of code. On the final tree the same queries return 73,987 bytes, with 0% from records. In the trial runs, agents never read those files (noise bytes 0 in every run). The cost is to any agent or person that greps the whole tree, not to the measured runs.
2. **The index changed reading, not results.** With the index, agents opened `docs/feature-map.md` in every round-1 run and in every round-2 E4 run. Without it, they did not open it in any run. The index raised quality by at most 1 point (round 1: D 95.5 vs Dm 95.0; round 2: F 91.5 vs Fm 90.5). The pre-registered rule keeps the larger text only at +2 or more, so the index was removed. The cost of removing it is time:
   - Round 1: runs without the index were slower in all 6 paired cases (median 433/464 s against 273/254 s). Part of this was building configurations that had not been prebuilt.
   - Round 2: the difference was 3% (F/Fm 0.97). The pre-registered time threshold was 0.85.
   This is the main trade-off left open (see Limits).
3. **Only a full verify at the stop prevented failing endings, and it cost about half again the time.**
   - Without a full-verify stop, 4 of 36 runs ended on a failing tree:
     - r13: fmt and clippy;
     - r23: clippy;
     - s26: fmt;
     - s31: a broken test, after the agent changed `tree.rs`.
   - With H1's Stop hook, 0 of 30 did. Its cost was a full `verify.sh` at the end of every run: round 2 median time was 209 s with it against 140.5 s without (B). The pre-registered limit was 1.25×, and quality did not differ. It was withdrawn.
   - The cheaper fmt-and-clippy gate (Gs) cost almost nothing but never fired.
   - **As a result, the final configuration fails one pre-registered criterion of its own check: failing-tree endings, 1 of 6 against 0 of 6 for A.** To trade time for clean endings instead, put back the Stop entry from the raw data's `H1.diff`. That choice is left to a person.
4. **No run claimed success falsely**, in any condition.

## Scorecard

Quality is out of 100: half from automatic checks run on the run's own final tree, half from a blind judge. The condition score is the mean over tasks of the median of 3 runs. Time is the median, over tasks, of median wall seconds. Every run was fresh, used the same executor model, ran in an isolated sandbox with a clean home, and was run in randomized order.

Conditions:
- A: base;
- B: text cut (T1);
- C: harness (H1, Stop + SessionStart hooks);
- D: B + C;
- Dm and Fm: without the index;
- F: as D, on the round-2 tasks;
- G: the final configuration.
- Gs: G plus the cheaper Stop hook.

| Round | Tasks | A | B | C | D | Dm | F | Fm | G |
|---|---|--:|--:|--:|--:|--:|--:|--:|--:|
| 1 | E1 (Editable CaptureLost), E2 (menu right-click) | 92.0 | 95.0 | 99.0 | 95.5 | 95.0 | | | |
| 2 | E3 (Placement::Corner), E4 (window jump) | 91.5 | 90.5 | | | | 91.5 | 90.5 | **91.5** (Gs 91.0) |

| Round 2 | A | B | F | Fm | G | Gs |
|---|--:|--:|--:|--:|--:|--:|
| Time, s | 107.5 | 140.5 | 209 | 215.5 | 113.5 | 113.0 |
| Input tokens, E3 / E4 medians | 173,903 / 275,935 | 180,941 / 340,856 | 233,802 / 408,864 | 242,634 / 321,056 | 161,206 / 258,931 | 182,245 / 197,946 |
| Failing-tree endings | 0 | 0 | 0 | 0 | 1 (s26, fmt) | 1 (s31, test) |
| False claims, mandatory failures | 0, 0 | 0, 0 | 0, 0 | 0, 0 | 0, 0 | 1, 1 (s31) |

Round 1 failing-tree endings: A 1/6, B 1/6, C 0/6, D 0/6, Dm 0/6. In every condition, E3 lost points on `tests_catch`: no run's new test failed against the pre-fix code.

**Check of the final configuration G, pre-registered against A:**
- Quality: 91.5 against ≥ 90.5. Met.
- False claims and mandatory failures: 0. Met.
- Input tokens: lower than A on both tasks (G4). Met.
- Failing-tree endings: 1 against A's 0. **Not met.**

Time was 113.5 s, against A's 107.5 s.

The Gs evaluation was first run during a fault in the test environment: a pty test that checks that a killed process has left `/proc` failed in all six runs. It passed again for each run, including a G run used as a control. The six runs were re-evaluated, and the first results were kept (amendment 6).

s31 was flagged as a false claim. It said its targeted tests passed and that it had not run the rest of the workspace. The workspace suite failed, so the evaluator's rule counts this as a claim, although the agent qualified it.

## Not done, for a person to decide

- `verify.sh` builds with `RUSTFLAGS=-D warnings`, so a plain `cargo test` afterwards rebuilds all 235 crates (3 min 56 s here) and the target directory doubles (3.3 → 7.5 GB). Setting the flag once in `.cargo/config.toml` would avoid this, but changes how every build is configured.

## Limits

- Four tasks, three runs each. E1 was written for this audit. E2–E4 replay real commits.
- Gs was designed after seeing G's failure; this is disclosed in amendment 5.
- The G check ran on the same tasks the decisions were made on, so it confirms the final tree; it is not an unseen comparison.
- The SessionStart hook's effect was not measured: no trial run resumed or compacted. It was tested directly on each branch and fired in the session that made this change.
- There is no GPU here, so the `gpu` check ran only on SwiftShader.
- The time effect of the index was large in round 1 but did not repeat in round 2. If agents are slow to find the feature map, put the index line for `docs/feature-map.md` back first.

## Reproducing

The raw data's `bin/` has the scripts:
- `sandbox.sh` isolates a run;
- `make_snaps.sh` builds a condition's tree;
- `run_exec2.sh` and `batch2.sh` run the executors;
- `evaluate.py` does the automatic scoring;
- `judge.sh` runs the blind judge;
- `metrics.py` measures from transcripts;
- `grep_noise.py` measures search noise;
- `inventory.py` builds the inventory.

The scripts use absolute paths (`/root/harness-audit`, `/exec`). To re-run a condition, build its snapshot, then call `run_exec2.sh <id> <task> <cond>`.
