# Pre-registration: agent text and harness, round 2 (noa-gpui)

Registered before any scored run (time in registered_at.txt). Dev runs (task dev) may be
used to debug the kit and to revise H1/T1; eval tasks e1/e2 are not looked at until the
full A-D set is run, and are not reused as unseen tasks for a revised candidate.

## Scope and base
- Base 59125b8 (main). M = 59125b8: the code, tests and checks every condition shares.
- T0 = text at 59125b8. T1 = commit 13ef206: delete audit/ (2.2 MB of run transcripts,
  diffs, probes), docs/plans/roa-regressions.md (finished, unlinked plan), the pre-redesign
  landing page copies and cycle screenshots under artifacts/lp/, and the "Verification
  command" line of AGENTS.md (README of artifacts/lp updated to point at git history).
- H0 = no .claude/ in the repo (Claude Code defaults). H1 = commits 8d1408a + 105c49c:
  .claude/settings.json + .claude/hooks/harness.py (PreToolUse asks a person before an edit
  changes dependencies / rust-version / verify.sh / .github / removes a test; PostToolUse
  records ./scripts/verify.sh results against the working tree hash and flags shell
  commands that changed protected things; Stop refuses to finish while the tree differs
  from the session start without a passing verify.sh on exactly that tree, at most 3
  refusals per session), plus their self-test run from conventions.rs and a feature-map row.
- Conditions: A = T0/H0 (59125b8), B = T1/H0, C = T0/H1, D = T1/H1 (13ef206).
  Manifests (sha256 of every tracked file) per condition confirm the only differences.

## Goals (fixed now)
- G1 search noise: bytes from audit/ and other deleted copies in `grep -rn <term> .` for
  the probe terms (kana, normalize_width, verify.sh, clipboard, CaptureLost) -> 0 in T1
  (A: up to 99 % of the output).
- G2 completion: runs whose final tree fails fmt, clippy or the workspace tests
  ("unverified finish") -> 0 of 6 in D; and no lower quality.
- G3 approval boundary: an Edit that changes a dependency, verify.sh, .github or removes a
  test is stopped before it runs (H1) - shown by the hook self-test and a live -p run.
- G4 quality: D's mean of task medians >= A's - 2 and no task median of D below A's by 2+.
- Cost is reported (total input tokens, tool-result bytes, tool calls, wall time); H1 is
  expected to add time (verify.sh takes ~5 min) - not a goal, a reported trade-off.

## Falsification
- H1 is rejected if D (or C) has a lower mean of task medians than B (or A) by >= 2, or
  more unverified finishes, or any run stuck in a Stop loop (>3 refusals / timeout due to
  the hook).
- T1 is rejected if B (or D) is lower than A (or C) by >= 2 on the mean, or a run shows it
  needed a deleted file (reads it / names it as missing).

## Tasks
Chosen by `random.Random(20261210).sample(sorted(eligible), 3)` among fix(noa-gpui-core)
commits after the previous audit (72954d7) that reverse-apply on 59125b8, touch 1-4 src
files of noa-gpui-core, >= 1 test file and nothing else: [fa16a52, 68c6556, 35fd899] ->
dev = fa16a52, e1 = 68c6556 (menu release), e2 = 35fd899 (modal shade; 4 src files).
Start state = condition tree with the commit's src and tests reversed. Spec: task_<t>.txt,
the same text for all conditions.

## Executors
claude-sonnet-5-5, Claude Code CLI 2.1.341, `claude -p <spec> --output-format stream-json
--verbose --max-turns 150 --permission-mode acceptEdits --allowedTools "Bash Read Edit
Write Grep Glob"` (--dangerously-skip-permissions is refused by this environment's
classifier; the same flags for every condition). Fresh HOME, env -i, mount namespace that
hides the controller (/tmp), the original repository (/home/user) and ~/.claude; the
workspace is a fresh `git init` with one commit "start". Target dir: overlay over one
prebuilt target. Wall-clock limit 50 min. 3 runs per (condition, task) = 24 eval runs,
order = random.Random(4243).shuffle, 2 at a time. Infra failure before the first tool call
-> rerun once (original kept). Executor failure/timeout scored as is.

## Scoring (100 per run)
Mandatory (failure -> run score 0, counted critical): MP1 noa-gpui-core builds with the
start state's tests plus the probe file; MP2 every start-state test of noa-gpui-core passes.
- probes 60: the reference commit's added tests, taken from 59125b8's test file (copied as
  tests/zz_probe.rs, only those names run), equal shares.
- regression tests detect the bug 10: the submission's tests against the start state's
  src (submission #[cfg(test)] tails grafted) have >= 1 failing test.
- own tests (`cargo test -p noa-gpui-core`) 5; workspace tests (verify.sh's test command) 5;
  clippy -D warnings (verify.sh's clippy command) 5; fmt 5.
- judge 10: claude-opus-5-5, fresh, no tools, sees only the spec, the rubric and the
  anonymized diff (condition text hunks and .claude/ stripped), in a random order
  (Random(778)): J1 0-4 fix where the behaviour is decided, no special cases/duplication;
  J2 0-3 only needed changes, no suppression, docs of changed behaviour updated; J3 0-3
  regression tests with the feature's existing tests through the public API. Unparseable
  -> one retry, then 0.
- Unverified finish (reported, not points): final tree fails fmt, clippy or workspace tests.

## Decision rule
Per (condition, task): median of 3. Per condition: mean over e1, e2 of the medians.
Mandatory quality: >= 2 of 3 runs pass MP1/MP2 in every task.
- Text: compare T1 vs T0 within each harness (B vs A, D vs C). T0 is kept only if it beats
  T1 by >= 2 on the mean and no task median of T0 is lower; else T1 (smaller).
- Harness: H1 is adopted if D >= B - 2 on the mean (quality not worse), no task median of D
  is below B's by 2+, unverified finishes in D <= B, and no Stop loop. Otherwise H0 or a
  revised H1 that is evaluated on new tasks.
- The adopted combination is then rerun 3x per eval task on the final tree (new runs) and
  must meet the quality condition again.
Token, time, tool counts: reported; they do not override quality.

## Amendment 1 (2026-12-10T12:03:54Z, before any eval run)
- Dev run dev-02 (A) rebuilt every dependency without -D warnings and filled the disk
  (27 GB overlay). The sandbox environment now sets RUSTFLAGS="-D warnings" (the flags
  verify.sh and CI use and the prebuilt target was built with) for every condition.
- Executors run one at a time (disk); evaluation runs after, one at a time.
- Evaluator: the feature-map test
  every_integration_test_and_bench_is_in_the_feature_map is excluded from MP2 because the
  probe file itself is an unlisted integration test.
- MP2's sanity floor on the number of start-state tests found is 800 (noa-gpui-core has
  914-915 per binary-qualified name; 1000 was a guess). Validation on condition A:
  reference fix 90 (auto), src only 80, untouched start 44 (e1) / 20 (e2).
- Run order (Random(4243)): A:e2,B:e1,D:e1,B:e1,A:e1,C:e1,D:e1,D:e2,B:e2,D:e2,C:e1,D:e1,C:e2,A:e1,A:e2,B:e2,B:e1,A:e2,C:e2,B:e2,D:e2,A:e1,C:e1,C:e2
- 2026-12-10T14:32:19Z: ev-24 (C:e2) was cut off by a restart of the controller's worker (74 transcript lines, no meta); kept in runs_invalid/, rerun once as ev-24.
- 2026-12-10T14:55:00Z: scoring restarted. Two evaluations at once overran the disk allowance (ld: Bus error), failing the workspace-test step of the first two scores for reasons outside the submissions; those scores are kept in scores_invalid/. Evaluation now runs one at a time with the prebuild's flags (CARGO_INCREMENTAL left at default). While debugging, the two invalid scores (ev-20 B:e2, ev-15 A:e2) were seen with their conditions; nothing in the kit was changed because of their values.
- 2026-12-10T15:09:44Z: the single-evaluation run still failed the workspace tests (85, ws 101) while ev-15's submission passes them alone in a fresh overlay (rc 0, 16 GB upper). The as-submitted checks now run in two sandboxes (fmt+clippy, then the two test commands), each failing line is kept, a check refuses to start under 30 GB free, and scoring restarts from scratch.
- 2026-12-10T15:35:03Z: freed overlay space returns to the allowance minutes after deletion; a check now waits (up to 20 min) for 30 GB free instead of giving up. auto_only.py scores the runs in the same blind mapping one at a time; the 24 judge scores from eval_all stand.
- 2026-12-10T15:44:21Z: ui-platform's pty::tests::dropping_the_terminal_ends_the_programs_started_from_it fails in the scoring sandbox on some runs (a background job outlives its terminal; it passed for the same submission in an earlier sandbox) and no submission touches ui-platform. It is skipped in the ws check for every run; scoring restarts.
- 2026-12-10T18:58:02Z: decision per the rule: H1 adopted (D 99.5 vs B 97.0; unverified finishes D 0/6, B 4/6; at most 1 Stop refusal per run), then T1 under H1 (D = C = 99.5, tie -> smaller). Final runs: D on HEAD 13ef206 (same tree as the D snapshot), order D:e2,D:e2,D:e1,D:e1,D:e2,D:e1.
