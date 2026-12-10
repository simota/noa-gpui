# Agent text and harness audit, round 2 (2026-12)

This directory exists only in the commit that adds it; the next commit removes it from the
tree so a grep of the repository does not return it (see that commit's message). Restore
with `git checkout <this commit> -- audit/harness-2026-12`.

- `prereg/prereg.md`: goals, conditions A-D, tasks, scoring and the decision rule, with
  every amendment dated. `task_*.txt` are the exact specs given to executors.
- `bin/`: sandbox, executor runner, evaluator, judge, metrics and summary scripts. They
  expect the scratch layout `/tmp/claude-0/s/337242865721/scratchpad/{exp,exec}`; change
  the two path constants to rerun elsewhere.
- `private/probes/`: hidden probe test files; `private/mapping_*.json`: blind ids -> runs.
- `scores/`, `blind/`: automatic and judge scores per blind id, and the anonymized diffs.
- `summary_ev.json`, `summary_fin.json`, `metrics_ev.jsonl`: unblinded tables.
- `runs/<id>/`: meta, submission diff and stat per run; `transcripts.tar.gz` holds the
  transcripts, invalid runs and scores, and the evaluator validation.
