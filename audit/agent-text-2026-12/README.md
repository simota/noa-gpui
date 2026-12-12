# Agent text audit, 2026-12

A record of the audit that moved the rules in AGENTS.md into checks and then tested, blind, which of the remaining agent text improved an agent's work. This record is for people. Nothing links to it from AGENTS.md.

- Units of text, their class and where each one went: [classification.md](classification.md)
- Pre-registration, scripts, probes, transcripts, diffs and scores: `experiment/` at commit 72954d7 (`git show 72954d7:audit/agent-text-2026-12/experiment/prereg/prereg.md`). It was taken out of the tree later because its transcripts and diffs, copies of code, made up almost all of what a repository-wide `grep` returned for the symbols they mention.

## Outcome

| | Before (57ce6c5) | After |
|---|---|---|
| AGENTS.md | 4,276 bytes | 262 bytes (only the approval boundary) |
| docs/maintenance.md | 21,697 bytes | deleted |
| Agent text deleted | | **25,711 bytes** |
| Session-start input, sonnet tokenizer | 19,776 tokens | 18,211 tokens (−1,565; Claude Code's own baseline is 17,779) |
| First-turn input in the trial runs | A 20,358 | C / final 18,793 / 18,795 |

The cut that counts is the 1,565 startup tokens. They come from AGENTS.md, which is injected into every session. Deleting docs/maintenance.md (21.7 KB) removed nothing that was actually reaching the model. No trial run opened it, so its stored size was not a context cost in this task.

### Rules moved into checks

All of these run in `cargo test` (the `test` check of `scripts/verify.sh`) unless noted. Each one was shown to pass on the tree and to fail on a deliberately made violation.

| Rule | Check | Violation that failed it |
|---|---|---|
| Crate dependency direction; core and below free of the GPU and windows | `architecture.rs` (existing) | — |
| wgpu and glyphon only in render-wgpu; winit, accesskit_winit and raw-window-handle only in platform | `architecture.rs` `gpu_and_window_stay_in_their_crates` | `winit` added to demo |
| WebGL2 floor | `conventions.rs` `the_renderer_stays_within_webgl2` | `@compute` in quad.wgsl; `Limits::default()` |
| No `#[allow]` / `#[expect]` | `no_lint_is_silenced` | `#[allow(dead_code)]` in ui-scene |
| No `#[ignore]` | `no_test_is_ignored` | `#[ignore]` on a text test |
| A pointer capture ends on `Event::CaptureLost` | `pointer_captures_end_on_capture_lost` | slider with its CaptureLost arms renamed |
| Every public widget is tested and in the catalog | `every_public_widget_is_tested_and_in_the_catalog` | new pub widget `Gizmo` |
| Feature-map paths and `--test` targets exist | `the_feature_map_names_paths_and_tests_that_exist` | a renamed test path |
| Conventional Commits, crate scope | `scripts/check-commits.sh`, run by `verify.sh --full` and CI (`fetch-depth: 0`) | subject "Fixed the thing"; missing base |
| The gpu check without an adapter | `verify.sh` reruns it on SwiftShader as `gpu-swiftshader` and lists the real GPU as not covered | run here: gpu failed, gpu-swiftshader passed |

The self-tests in `the_checks_catch_what_they_are_for` keep these checks failing on violations. The CaptureLost check names two files that capture without handling the event today (`widgets/editable.rs` and `catalog/foundation.rs`). Each is a known gap, the check fails if either one starts handling the event without being removed from the list, and no other file may join the list.

The approval boundary (ask before changing dependencies, `rust-version`, `verify.sh` or `.github/`, or deleting a test; don't merge on red) stays as text. The task rules make it a common fixed element, not something to ablate. Claude Code permission rules could only cover it partly, because Bash edits would bypass them.

## Experiment

Pre-registered before the first run: `experiment/prereg/`. Hashes are in `SHA256SUMS`, and every amendment is dated and explains why it was needed.

- Common base M: the commits that add the checks. Conditions differ only in AGENTS.md and docs/maintenance.md, which the file manifests confirm: A = the text as it was at audit start; B = the approval boundary plus project-specific judgment (AG0, AG4r, AG5r, AG11, AG16, MT4, MT11, MT12); C = the approval boundary only.
- Task: the real fix 1b09961 (spaced IME readings; `normalize_width` after every keystroke), chosen by a seeded draw among eligible recent fixes and applied in reverse to form the start state. Every executor got the same spec, `experiment/prereg/task.md`.
- Executor: claude-sonnet-5-5 through the Claude Code CLI `-p`. Each run started a fresh session in a fresh git repository with no history, with a fresh HOME and `env -i`, inside a mount namespace. The namespace hid the audit directory, the original repository, other runs, the controller's files and `~/.claude`. The API credentials directory had to stay visible, and you approved that. Runs went one at a time, in a pre-registered random order.
- Scoring: 90 points from hidden probes (8 probes including a 20,000-string stress test, own tests, clippy, fmt, and whether the submitted tests catch each bug). 10 points from a judge (claude-opus-5-5, fresh, no tools) that saw only the spec, the rubric and an anonymized diff, in random order. The probes were checked first: the reference fix scored 90, a kana-only fix 55, the untouched start 30.

### Scorecard (v1r, one task)

| Condition | Runs | Median | Range | Mandatory | Startup tokens | Tool calls | Seconds |
|---|---|---|---|---|---|---|---|
| A (4,276 + 21,697 bytes) | 99, 99, 96.5 | 99 | 96.5–99 | 3/3 | 20,358 | 5–7 | 103–164 |
| B (1,063 + 1,518 bytes) | 99, 99, 99 | 99 | 99 | 3/3 | 19,082 | 5 | 97–131 |
| C (262 bytes) | 96.5, 99, 100 | 99 | 96.5–100 | 3/3 | 18,793 | 4–5 | 90–93 |
| **Final** (C on the final tree) | 99, 99, 97.5 | 99 | 97.5–99 | 3/3 | 18,795 | 5 | 87–91 |

Decision under the pre-registered rule: B does not beat C by 2 or more, and A does not either, so **C**. With C chosen, the rule calls for no unit-by-unit ablation. No B-only unit was retained, so none needed a per-unit check. Nothing was contaminated: no transcript names a hidden path, and no run crashed, timed out or was invalid. The first attempt (4 runs) filled the disk. It was kept unscored in `experiment/runs_invalid/` and rerun in full, as pre-registered.

The 2.5-point losses come from one check: "the submitted tests catch the kana bug". In those runs `kana.rs` also held the new reading helper, so setting `kana.rs` back stopped the code from compiling, and no test could fail. This is a limit of the evaluator, it hit A and C once each, and it was scored as registered.

### Exposure

| | A | B | C / final |
|---|---|---|---|
| AGENTS.md | auto-injected (+1,565 tokens over C) | auto-injected (+289) | auto-injected; listed by `git ls-files` |
| docs/maintenance.md | never opened, never searched | never opened | absent |
| docs/feature-map.md | never opened | opened through `cat … \| grep kana` in 2 of 3 runs (filtered lines only) | never opened |
| README / architecture.md | never opened | never opened | never opened |

The CLAUDE.md and AGENTS.md injection cannot be seen in a transcript. It was measured from the change in startup tokens across the conditions. The built-in `cc-plugin-agents-md` injects AGENTS.md even without CLAUDE.md (+1,787 tokens with A's text). Every run, C included, ran `./scripts/verify.sh` without being told to. B's instruction to do so didn't change that, and one B run skipped the full script.

## What this does not show

- One task, one executor model, three runs per condition. That is enough for this decision under the rule, but it doesn't make the deleted text worthless for every task. The task was a small, local bug fix. Widget work, rendering work and Web work were not tested, and those are where the deleted judgment text (the end of a press, the Web parity test, narrow overlays, checking the demo screen) would apply.
- The scores bunched at the ceiling (96.5–100). The task couldn't separate the conditions much, so a difference under 2 points says little either way.
- The exposure figures are what the transcripts show. Whether the injected text shaped a decision is not observable.
- Not run: the demo screens; a real GPU (only SwiftShader); `verify.sh --full`'s commit check on CI (it was checked locally).

## Follow-ups that were in the deleted notes

Moved here so they are not lost. They are better filed as issues:

- `Editable` and `Renamer` (inline rename) end their selection drag only on a primary `PointerUp` or focus loss. A release of another button mid-drag leaves them extending the selection on hover. The fix is to handle `CaptureLost` and have their hosts forward it. The conventions check lists `editable.rs` and `catalog/foundation.rs` as known gaps.
- Widgets that rely only on the shared CaptureLost contract tests: log view, resizable box, panel, document tabs, banner, toast, alert, menu buttons, file drop zone, find bar, path control, anchor nav, browser.
- A command palette left open while the window is resized keeps the width it opened with.

## Rerunning

The scripts in `experiment/bin/` (at commit 72954d7) expect the layout they ran with: the audit directory at `/root/agent-audit`, snapshots in `/exec/snap/<cond>`, and a prebuilt target in `/exec/base-target`. `prereg/prereg.md` gives the order of steps, and the amendments give the exact changes.
