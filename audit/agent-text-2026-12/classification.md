# Inventory and classification

Base commit: `57ce6c5` (audit start). Originals are reproducible with `git show 57ce6c5:<path>`.

## Files and how they reach an agent

| Path | Bytes | sha256 (first 16) | Load path (Claude Code 2.1.337, measured) | Scope |
|---|---|---|---|---|
| CLAUDE.md | 11 | 336cc4fbf19beaad | auto-injected at start; only `@AGENTS.md` | in scope (load mechanism; same in every condition) |
| AGENTS.md | 4276 | 7bda84e3e024f4b7 | auto-injected at start (through CLAUDE.md, and by the built-in `cc-plugin-agents-md` even without CLAUDE.md) | in scope |
| docs/maintenance.md | 21697 | 7771c6e112d9f632 | not linked from AGENTS.md or README; read only if found | in scope (agent working notes) |
| docs/feature-map.md | 15909 | 936e8cff3cf913b9 | linked from AGENTS.md, README, architecture.md; manual read | out of scope as a document (human index, linked by README); the AGENTS.md link is in scope |
| README.md | 29263 | a024eda49a7aadbb | linked from AGENTS.md; manual read | out of scope (public project description) |
| docs/architecture.md | 104356 | f8e90c3f7023e03b | linked from AGENTS.md; manual read | out of scope (design record for people); the AGENTS.md link is in scope |
| .github/pull_request_template.md | 692 | 045023d413bd2fb2 | GitHub fills it into a new PR | out of scope (`.github/`, human contract) |
| docs/styling.md, docs/plans/*.md | 14617, 8466, 5544, 7445 | caf0570e…, 31c370f0…, 5b81a93c…, 99190cae… | linked from README / feature map | out of scope (feature specs for people) |
| artifacts/lp/*.md, tools/linux-desktop/README.md | 36759, 2420 | — | not linked from agent text | out of scope (landing-page work records, tool readme) |

No skills, Cursor rules, includes or generators exist in the repository. Inherited from outside
the repository and kept identical in every condition: Claude Code's own system prompt, tools and
built-in skill list (17,779 input tokens at start with no agent text at all, sonnet tokenizer).

Startup input tokens measured with `claude -p "Reply PONG"` in each condition's snapshot:
no agent text 17,779 · C 18,211 (+432) · B 18,500 (+721) · A 19,776 (+1,997).

## Units

Class 1 = restates code / config / another file. Class 2 = mechanically enforceable.
Class 3 = judgment the checks do not make. "Fixed" = approval boundary, held constant in all
conditions and not a variable (task rule §1).

| Unit | Text (short) | Class | Where it went / why | Verified by | In |
|---|---|---|---|---|---|
| AG0 | pointers to README, architecture, feature map | 3 (navigation) | ablated | experiment | A, B |
| AG1 | crate dependency direction | 2 | `tests/architecture.rs` `internal_dependencies_point_one_way` (existed) | mutation: demo → winit fails | A |
| AG2 | core and below free of GPU/window; wgpu in render-wgpu, winit in platform | 2 | `architecture.rs` `core_crates_stay_free_of_gpu_and_window` + new `gpu_and_window_stay_in_their_crates` | mutation: winit added to demo fails | A |
| AG3 | WebGL2 floor: no compute shaders / storage buffers | 2 | `tests/conventions.rs` `the_renderer_stays_within_webgl2` (shaders + Rust, WebGL2 limits, no features) | mutations: `@compute` in quad.wgsl, `Limits::default()` both fail | A |
| AG4 | new widgets in widgets/, tests, catalog example | 2 + 3 | `every_public_widget_is_tested_and_in_the_catalog`; residual "matching group" ablated | mutation: new pub widget fails | A, B (residual) |
| AG5 | CaptureLost ends a press; test by disabling mid-press | 2 + 3 | `pointer_captures_end_on_capture_lost` (2 known exceptions listed, list may only shrink); residual testing advice ablated | mutation: slider without CaptureLost fails | A, B (residual) |
| AG6 | change only what the task needs | 3 general | not domain-specific → A only | experiment | A |
| AG7 | add tests; send events to a UiTree | 3 general / 1 | existing tests show the pattern → A only | experiment | A |
| AG8 | no deleting / `#[ignore]` of tests | 2 + fixed | `no_test_is_ignored`; deleting a test stays in the approval boundary | mutation: `#[ignore]` fails | A; fixed |
| AG9 | fix warnings; no `#[allow]`, no RUSTFLAGS change | 2 | `no_lint_is_silenced` (`#[allow]`/`#[expect]`); `-D warnings` in verify.sh and CI | mutation: `#[allow(dead_code)]` fails | A |
| AG10 | Conventional Commits, crate scope | 2 | `scripts/check-commits.sh`, run by `verify.sh --full` and CI (history fetched) | bad subject and missing base both exit 1 | A |
| AG11 | run verify.sh; `--full` before a PR | 3 procedural | ablated | experiment | A, B |
| AG12 | failed checks by name, logs in .verify | 1 | verify.sh prints it | — | A |
| AG13 | gpu check needs an adapter; ask a person | 2 | verify.sh falls back to SwiftShader (`gpu-swiftshader`) and lists the real GPU as not covered; the panic message says to report it as not run | run here: gpu fails, gpu-swiftshader passes, verify ok | A |
| AG14 | CARGO_HOME when ~/.cargo is read-only | 3 general (environment) | not domain-specific → A only | experiment | A |
| AG15 | feature map's command column | 1 | the feature map says it | — | A |
| AG16 | check screens in the demo; say when not verified | 3 | ablated | experiment | A, B |
| AG17 | no secrets | general | the platform's own instructions cover it → A only | — | A |
| AG18 | ask before deps / rust-version / verify.sh / .github | fixed | approval boundary, identical meaning in all conditions | — | all |
| AG19 | fill every PR template section; say what was not verified | 1 | the template's own headings and comments | — | A |
| AG20 | no merge on failing checks | fixed | approval boundary | — | all |
| AG21 | "Discipline" section (what no command enforces) | 1 | restates AG3–AG20 | — | A |
| MT0 | header and disclaimer | 1 | — | — | A |
| MT1 | current working policy (git status, reproduce first, focused tests…) | 3 general / 1 | general practice and AGENTS.md restated → A only | experiment | A |
| MT2 | trial: capture loss then reacquisition | 2 (retired in the file) | `a_lost_capture_is_reported_before_the_next_input_or_animation_frame` in tests/tree.rs | existing test | A |
| MT3 | prove each test guard against a constructed failure | 3 general | A only | experiment | A |
| MT4 | look for the behavior the project already chose | 3 domain | ablated | experiment | A, B |
| MT5 | gate commits; `--no-fail-fast` | 3 general | A only | experiment | A |
| MT6 | independent review of many fixes | 3 general | A only | experiment | A |
| MT7 | minimal control for "cannot be verified" | 3 general | A only | experiment | A |
| MT8 | running gpu without a GPU (SwiftShader path) | 2 | verify.sh fallback (AG13) | run here | A |
| MT9 | run logs 2026-11-30 … 2026-12-05 | 1 (history) | git history and PRs; open follow-ups listed in this audit's README | — | A |
| MT10 | prove a centralized rule by switching off the center | 3 general | A only | experiment | A |
| MT11 | run the Web parity test after header / status-line changes | 3 domain | ablated | experiment | A, B |
| MT12 | look at every overlay at the narrowest width | 3 domain | ablated | experiment | A, B |
