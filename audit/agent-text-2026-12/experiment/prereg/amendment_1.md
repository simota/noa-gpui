# Amendment 1 (before any trial run; no results seen)
- MP2 is the start state's crates/ui-core test files (existing behavior must not regress),
  not BASE_COMMIT's: BASE's files contain the fix's own assertions, which would turn every
  partial fix into a mandatory failure and duplicate probes p1/p5. Probes p1-p8 score the fix.
- "Regression tests detect the bug" is implemented in bin/evaluate.py: (reading) all changed
  ui-core src files except kana.rs set back to the start state, (kana) kana.rs set back; in
  both, the submission's #[cfg(test)] modules are kept; 2.5 points each when any test fails.
- The executor and judge sandbox leaves /home/claude (API credentials) visible; the user
  approved this. Everything else listed in prereg.md stays hidden.
- Evaluation code, judge prompt and probes are fixed by the hashes appended to SHA256SUMS.
2026-12-05T06:13:38Z

# Amendment 2 (before any trial run)
- evaluate.py: the sanity floor on the number of existing tests was 1000; the start state has 786 (validation showed MP2 false with no failing test). Floor set to 700.
- run_exec.sh: stdin from /dev/null (the CLI otherwise waits 3 s for stdin).
2026-12-05T06:15:01Z

# Amendment 3 (infrastructure failure, before any scoring)
- Attempt 1 (v1-01..04): the disk filled (ENOSPC) with three concurrent runs; v1-01..03 hit it, v1-04 was stopped. All four are kept in runs_invalid/ unscored and the whole pre-registered order is run again as v1r-01..09, one run at a time. Nothing was scored or judged.
2026-12-05T06:19:30Z

# Amendment 4
- run_exec.sh diffed against the name "start" (a commit message, not a ref), giving empty diffs; it now diffs against the root commit. v1r-01 diff regenerated from its kept workspace; nothing scored yet.

# Final check registration
- v1r results: medians A 99, B 99, C 99; all runs pass mandatory probes. Rule -> C. No ablation (prereg: C chosen).
- Final set = C text on final M (commit d0ca876: README, feature map row, architecture.rs comment, audit/classification.md). Snapshot F (manifest_F.sha256). 3 new runs fin-01..03, same scoring; minimum quality = 2 of 3 pass mandatory.
2026-12-05T07:04:20Z
