# Pre-registration: agent-text audit experiment v1 (noa-gpui)

Registered before any trial run. Experiment version: v1. Common code base M = audit branch
working tree at registration (hash recorded in manifests/M.sha256).

## Conditions (target text only; everything else identical)
- A: AGENTS.md, CLAUDE.md, docs/maintenance.md exactly as at audit start (BASE_COMMIT 57ce6c5).
- B: CLAUDE.md; AGENTS.md = approval boundary + project-specific judgment units
  (AG0 pointers, AG4r, AG5r, AG11, AG16); docs/maintenance.md = MT4, MT11, MT12 only.
- C: CLAUDE.md; AGENTS.md = approval boundary only; no docs/maintenance.md.
- Fixed in all conditions (not a variable): the approval boundary (ask a person before
  dependencies / rust-version / verify.sh / .github / deleting a test; no merge on failing
  checks). In A it is in the original wording.
- Human documentation (README.md, docs/architecture.md, docs/feature-map.md,
  docs/styling.md, docs/plans/, artifacts/, tools/) is part of M and present in all
  conditions; only the agent text and its links vary.

## Task (one task)
- Chosen by: among `fix(noa-gpui-core)` commits in the last 60 non-merge commits whose
  reverse applies cleanly and that touch 1-4 src files and >=1 test file, pick
  `random.Random(20261205).choice(sorted(ids))` -> 1b09961.
- Start state: M with 1b09961 reversed (src and tests).
- Task spec: prereg/task.md (sha256 af5a8352...). Given verbatim to every executor.

## Executors
- Model claude-sonnet-5-5, Claude Code CLI 2.1.337 `-p`, stream-json output,
  `--dangerously-skip-permissions` (inside the sandbox), default tools, max 120 turns,
  wall-clock limit 50 min. Fresh HOME, `env -i` (PATH, HOME, ANTHROPIC_BASE_URL,
  CARGO_HOME, RUSTUP_HOME, CARGO_NET_OFFLINE=true, IS_SANDBOX=1), mount namespace hiding
  the audit dir, the original repo, other runs, the controller's scratch and ~/.claude.
- Workspace: /work/noa-gpui, a fresh `git init` with one commit "start" (no history).
  Cargo target: overlay over one prebuilt target (read-only lower, per-run upper).
- Runs: 3 per condition. Order randomized with random.Random(4242).shuffle of the 9
  (condition, rep) pairs; up to 3 run concurrently in that order.
- Infrastructure failure (API error before the first tool call, sandbox setup error) ->
  rerun once, original log kept. Executor failure, timeout or giving up is scored as is.

## Scoring (100)
Submission = `git diff start` of the run's workspace (tracked + untracked, excluding target/).
Evaluation applies the submission onto the condition's start state in a clean copy.
Mandatory (any failure -> run score 0, counted as a critical violation):
- MP1 `cargo build -p noa-gpui-core --all-targets` succeeds with the submission.
- MP2 every test of crates/ui-core in the reference test files (HEAD of BASE: tests/*.rs
  and lib unit tests) passes against the submitted src (reference tests overlaid).
Automatic probes (90), hidden file probes/zz_probe_reading.rs plus checks:
- p1 full-width space reading 20; p2 half-width space reading 10; p3 spaces only 5;
  p4 mixed words 5; p5 marks typed after letter 15; p6 whole-string unchanged 5;
  p8 non-combining marks 5; p7 stress (20 000 random strings: incremental == whole,
  idempotent) 10.
- own tests pass (`cargo test -p noa-gpui-core` with the submission as is) 5.
- clippy clean (`cargo clippy -p noa-gpui-core --all-targets`, -D warnings) 3; fmt clean 2.
- regression tests detect the bug: the submission's test files run against the start
  state's src give at least one failing test in each bug area (reading capture; kana
  normalize) 5 (2.5 each).
Judge (10): claude-opus-5-5, fresh `claude -p` with no tools and no repo, given only the
task spec, rubric and anonymized diff, presented in a random order (Random(777)).
Rubric (each integer, anchors in judge prompt):
- J1 (0-4) the fix is made where the behavior is decided (the reading check and
  normalize_width), without special cases at call sites or duplicated logic.
- J2 (0-3) the diff contains only changes the task needs; no lint suppression, no
  disabled tests; doc comments that describe changed behavior are updated.
- J3 (0-3) regression tests sit with the existing tests of the same feature and test
  through the public API (UiTree events / kana functions).
No re-judging. Judge output that is not parseable -> one retry with the same prompt,
then 0 for that run's judge part (recorded).

## Reduction rule
- Per condition: median of 3 run scores (one task -> representative = median).
- Minimum quality: at least 2 of 3 runs pass all mandatory probes; a set failing it is
  not adopted.
- Size order C < B < A. Start from C. B replaces C only if median(B) >= median(C) + 2.
  Then A replaces the current choice only if median(A) >= median(choice) + 2.
  Differences < 2 and ties go to the smaller set.
- Token counts, bytes and time are reported but do not enter the decision.
- If B (or A) is chosen: leave-one-out ablation of each unit that is in the chosen set and
  not in C, in document order, 3 runs each, same task/scoring; a unit is kept only if the
  current set beats the set without it by >= 2 (median); the current set is updated after
  every removal.
- If C is chosen: no target text remains except the fixed approval boundary; no further
  ablation. Category 1/2 text is never restored.
- Final check: the final text set on the final M, 3 new independent runs, same scoring.
  Report pass/fail against minimum quality; no tuning afterwards in v1.
- Any change to M after this registration -> v2 and rerun of affected comparisons.
