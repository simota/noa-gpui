# Maintenance notes

Working notes for continuing evidence-based improvements. These notes do not grant
permissions or replace `AGENTS.md`, the repository's checks, or the user's instructions.
Before resuming, compare the recorded revision and changes with the current tree.

## Current working policy

- Start with `git status`, `AGENTS.md`, this file, recent commits, open pull requests,
  and the relevant rows of `docs/feature-map.md`. Preserve existing changes.
- Prioritize reproducible violations of documented behavior over speculative cleanup.
  Compare user impact, evidence, testability, implementation cost, and compatibility.
- Work on one coherent theme at a time. Keep unrelated fixes in separate pull requests.
- Record the expected behavior and reproduce the failure before changing production
  code. Exercise the public API through the existing test harness where possible.
- Keep dependency direction and public APIs intact. Run focused tests first, then the
  required `./scripts/verify.sh` and `./scripts/verify.sh --full` checks. Report actual
  failures separately from unavailable checks; an alternative is not automatically
  equivalent to the original check.
- Stop broadening tests once the identified risk and required gates are covered.
  Retain concrete follow-up candidates rather than expanding the current fix.

These rules follow the repository's existing contribution and verification contracts.
Changes to this policy must cite an observation, an application condition, a specific
new action, the expected benefit, and how that benefit will be checked. New rules are
trials until a later applicable task supplies evidence for retaining them.

### Trial: test capture loss followed by capture reacquisition

- Evidence: the first six regressions passed with an animation-time capture guard,
  but NumberInput could reacquire capture for a text press before that frame and
  resume the old arrow. A seventh regression reproduced the extra value change.
- Apply when a widget retains pointer state across scheduled events.
- Before accepting the fix, test both losing capture and starting another interaction
  on the same widget before the scheduled callback. Deliver pending lifecycle events
  in the same order as the application (`prepare` may deliver focus changes).
- Expected benefit: catch stale input state crossing into the next interaction.
- Confirm on the next applicable fix by checking whether this sequence finds a missing
  case that the ordinary disable/re-enable tests do not. Keep this rule as a trial
  until then; do not broaden every UI test into a lifecycle matrix.

### Trial: prove each test guard against a constructed failure

- Evidence (2026-12-01): two guards were added to `render.e2e.mjs`. The backend-log
  check failed as meant against a dist with the WebGL2 build in place of the WebGPU
  one, so it stayed. A device-lost hook stayed silent against the flags known to lose
  the device, so it was removed rather than kept as untested reassurance.
- Apply when adding an assertion whose purpose is to catch a failure mode, not to
  describe the expected result.
- Construct that failure (swap a file, revert the fix, change a flag) and keep the
  guard only if it fails.
- Confirm on the next applicable test change.

### Trial: check "cannot be verified here" against a minimal control

- Evidence (2026-12-01): two records said the WebGPU Web build "panics in the
  renderer" in headless Chromium. A 10-line WebGPU page with no project code failed the
  same way, which showed a harness flag problem. Under other flags the build ran, and a
  real color bug became visible.
- Apply when a record or failure blames the environment for an unverifiable result.
- Reproduce with the smallest control that has none of the project's code before
  accepting it, and change one environment variable at a time.
- Confirm on the next "not verified" item met.

### Running the `gpu` check without a GPU

Playwright's Chromium ships SwiftShader's Vulkan driver. With
`VK_ICD_FILENAMES=/opt/pw-browsers/chromium-1243/chrome-linux64/vk_swiftshader_icd.json`
(the path depends on the installed Chromium) wgpu finds a Vulkan adapter, and
`./scripts/verify.sh` runs the 19 GPU render tests. It is a software rasterizer: it does
not stand in for real GPUs, but it catches what an adapter-less sandbox cannot.

## Run: 2026-12-01 (WebGPU parity)

- Goal and results: [docs/plans/webgpu-parity.md](plans/webgpu-parity.md). Done; next
  candidate: recovering from a lost WebGPU device, then wiring `apps/web/tests/run.sh`
  into CI (needs a maintainer).

## Run: 2026-11-30

### Scope and success criteria

- Baseline: `119ae5eb7e000464ef2b553e09712f3d894b9109` (`main`), clean worktree.
  Existing CI run `45128529741` passed all six jobs. Open PR #28 changes WebView;
  this work does not overlap it. No previous maintenance policy or resume file exists.
- Budget: at most 60 minutes from the start of this run and two themes; never increase
  the limit just to continue. Stop after a verified, reviewable result, at the budget,
  or when no remaining change can be justified and verified.
- First goal: stop Stepper and NumberInput's held-arrow repetition when their pointer
  capture is lost, including disabling an ancestor and hiding/showing the control.
- Observe values, `ValueChanged` messages, and animation requests through `UiTree`.
  Re-enabling without another press must not resume the previous interaction; a new
  press must still step immediately and repeat after the normal delay.
- Keep normal pointer, keyboard, accessibility, and unrelated animations unchanged.
  Do not suppress animation delivery to disabled widgets globally.
- Switch hypothesis if the public-API reproduction does not fail. If local execution
  is unavailable, inspect the reason and use existing CI without weakening its gates.

### Current state

- Implemented: both controls discard a held arrow when an animation frame arrives
  without capture. NumberInput also drops the old arrow before a new primary press,
  so a text press cannot restart a cancelled repeat.
- Baseline reproduction: 65 existing tests passed; six new tests failed with `2.0`
  instead of the expected `1.0`. The additional reacquisition test failed against the
  animation-only guard. After the complete fix, all 72 values/inputs tests pass.
- `cargo test -p noa-gpui-core --test values --test inputs --no-fail-fast`: 72 passed.
- `./scripts/verify.sh --full`: `verify: ok`. All nine checks passed: formatting,
  workspace Clippy, 860 workspace tests/doctests, 44 renderer tests/doctests (including
  19 GPU render tests), both wasm Clippy backends, and all three benchmarks.
- Local Rust was absent initially; an isolated toolchain and locked dependencies were
  installed outside the repository. No dependency, MSRV, or verification gate changed.
- Independent review found no remaining blocker. The fix meets its success criteria.
  The demo's actual window, physical input, browser runtime, and Rust 1.90 have not
  been exercised here. OS release builds are covered separately by the existing CI.
- Next operation: preserve the verified fix on `fix/numeric-repeat-capture`, open a
  draft pull request, and inspect its CI. Then reproduce the font-cache candidate
  before starting a second theme; more than 40 minutes of the original budget remain.

### Deferred candidates

- `TextStore::load_font` leaves recent layouts reusable after the font database changes.
  Reproduce with a live missing-glyph layout, then register the bundled Japanese font
  and create the same text. Standard demo startup loads fonts before creating layouts,
  so the suspected impact is limited to later registration through the public API.
- Text editing and table keyboard handlers still infer Apple Command from the currently
  held modifiers in some places despite `command_is_meta` being available. Reproduce
  Ctrl+Super on a non-Apple platform before proposing a separate change.
