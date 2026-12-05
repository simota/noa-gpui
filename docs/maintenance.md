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
- Retired (2026-12-05): widgets no longer guard against capture loss themselves. The
  tree sends `Event::CaptureLost` before the next input event, animation frame or
  layout, so a new press cannot overtake the old one's end;
  `a_lost_capture_is_reported_before_the_next_input_or_animation_frame` in
  `tests/tree.rs` pins that order once for every widget.

### Trial: prove each test guard against a constructed failure

- Evidence (2026-12-01): two guards were added to `render.e2e.mjs`. The backend-log
  check failed as meant against a dist with the WebGL2 build in place of the WebGPU
  one, so it stayed. A device-lost hook stayed silent against the flags known to lose
  the device, so it was removed rather than kept as untested reassurance.
- Apply when adding an assertion whose purpose is to catch a failure mode, not to
  describe the expected result.
- Construct that failure (swap a file, revert the fix, change a flag) and keep the
  guard only if it fails.
- Confirmed (2026-12-01, bug sweep): every regression test of that run was run with
  only its fix taken out. It showed that a TextField selection drag needed no fix
  (focus loss already ends it), so that change was dropped. Retained. Take out only
  the fix: `git stash` of the source took the new test with it once.

### Rule: look for the behavior the project already chose before changing it

- Evidence (2026-12-01): three suspected bugs were intended. A test pins that Ctrl+Super
  matches Ctrl shortcuts off Apple platforms; the demo registers Cmd+F on a hidden
  `FindBar` to show it; the furigana demo relies on `TextField::set_text` skipping
  its own text.
- Apply before changing behavior that a reviewer or agent called wrong: search the
  tests, the demo and the docs for the case, and change the docs instead when the code
  is what the project relies on.

### Rule: gate commits and multi-binary test runs

- Evidence (2026-12-01): a commit chained after Clippy with `;` went in with a Clippy
  error; `cargo test --test a --test b` stopped at the first failing binary and hid
  the others' results.
- Commit only after `[ -z "$(cargo clippy … 2>&1 | grep -E '^(warning|error)')" ] &&`;
  use `--no-fail-fast` when one run checks several binaries.
- Keep changes that wait for a later commit out of the index, and name the paths of
  each commit (`git add <paths>`): `git commit -a`, and later a plain `git commit` with
  these notes still staged, took them into code fixes, which had to be split again.

### Rule: have the fixes reviewed by someone who did not write them

- Evidence (2026-12-01): an independent read of the run's 38 fix commits found three
  regressions the run's own tests missed (a range knob dragged into the other moved
  it; a press with another button mid-drag made a window jump; an unreaped child on a
  failed descriptor clone) and a browser behavior to guard against (Option reported as
  AltGraph on macOS).
- Apply when a run changes behavior in many places: before the pull request, give the
  whole diff to a reviewer with the areas that changed most, and write a test for each
  finding before fixing it.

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

## Run: 2026-12-05 (the end of a press has one owner)

- Baseline: `eff72d1` (`main`). `./scripts/verify.sh` with SwiftShader passed all four
  checks before any change.
- Wall: the rule "a press or drag ends when the pointer capture is taken away" lived in
  about 40 `!cx.has_capture()` checks across 33 widget files, each resetting its state
  on whatever event happened to arrive next. Two fix commits of the 2026-12-01 sweep
  touched 30 files to add them, a trial rule existed only to catch their ordering race,
  and the two widgets nobody had added a check to were still broken: a Toolbar button
  or a Desktop dock item pressed, then hidden or disabled and shown again, stayed drawn
  pressed, and the later release clicked it.
- Change: `UiTree` sends `Event::CaptureLost` to a widget whose capture ended without
  its own `release_pointer` (release, disable, hide, `take_subtree`, another capture, a
  drag's end), once, before the next input, animation frame or layout. Every widget
  handles that event instead of checking the capture; `Scroller` is forwarded it like
  other events, and `EdgeScroll` no longer checks the capture (its hosts stop it).
  A new widget follows one rule (AGENTS.md); docs/architecture.md, "The end of a press".
- Evidence that the rule now has one owner: with the single line in `set_captured` that
  queues the event taken out, 26 tests in 9 binaries fail (every capture-loss
  regression of the sweep, the new tree contract tests and the toolbar and dock tests).
  The toolbar and dock tests failed on the baseline code.
- Independent review: one regression (a widget disabled or hidden mid-press and then
  moved with `take_subtree` before any frame lost its `CaptureLost`; fixed in `detach`,
  with a test that failed first), one ordering gap (an accessibility action now ends
  interrupted presses first), and the demo's two capture users (`kit.rs`), converted.
- Open, older than this run: `Editable` and `Renamer` (inline rename) reset their
  selection drag only on a primary `PointerUp` or focus loss, so the release of another
  button mid-drag leaves them extending the selection on hover. Fix by handling
  `CaptureLost` there and having their hosts (text fields, number input, find bar,
  toolbar search, rule editor, outline and collection rename) forward it; test with a
  secondary release mid-drag.
- Not changed: `Editable`'s selection drag (focus loss ends it; recorded as not a bug),
  the rule editor's and command palette's positive capture checks (they route events,
  they hold no press).
- First attempt that proved nothing: a test that disabled a pressed Button, Checkbox,
  Switch, Disclosure, Segmented control or Pressable and compared drawings passed on the
  baseline, because disabling also ends hover and `HoverChanged` reached the old lazy
  check. It was replaced by a test that fails when the tree stops sending the event.

### Trial: prove a centralized rule by switching off the center

- Evidence (2026-12-05): taking out the one line that queues `CaptureLost` failed every
  earlier per-widget regression test, which showed they all go through it now, and
  showed which converted widgets had no test of their own. Outline and collection
  drags got one; log view, resizable box, panel, document tabs, banner, toast, alert,
  menu buttons, file drop zone, find bar, path control, anchor nav and browser still
  rely on the shared contract tests (each drops one field on the event).
- Apply when replacing checks spread over many places with one mechanism: disable the
  mechanism and list which old tests fail and which converted places none covers.
- Confirm on the next consolidation by whether the list finds an untested place.

## Run: 2026-12-05 (catalog and mini OS UI)

- Baseline: `b602731` (`main`). Screens checked before any change: the desktop
  `--snapshot` (CPU) with `--replay` recordings, and the WebGL2 Web build in headless
  Chromium driven by Playwright (mouse, wheel, keyboard) at 1280, 721, 719, 700, 390 and
  360 px wide.
- Walls found and what changed:
  - Finding one of the catalog's 93 sections needed scrolling the sidebar or knowing ⌘K
    (only in View). The header now has a search box (`HeaderButton`) that opens the
    palette and shows its shortcut. Sections are listed by their bare title ("Go to …"
    let any query with g, o or t match every section) and found by the types and
    events their description and card captions name ("table" finds Data grid, Grouping,
    Remote rows). `CommandPalette` keywords now match one word at a time, and
    `empty_text` says what to try.
  - The sidebar lost the reader: past its first screen the highlighted section was out
    of sight, and after a flick the highlight stayed on an old section until the pointer
    moved (momentum scrolls without input). `AnchorNav` keeps the highlight in view
    (`UiTree::reveal`), and the catalog syncs it in `prepare`.
  - Below about 600 px the 200 px sidebar left the content too narrow for a 300 px
    card. Below 720 px the sidebar gives way to a header button that opens the sections
    in a drawer, scrolled to the section being read. The palette narrows to the window.
  - The mini OS dock did not show which apps were open, and the unread badge floated
    beside its button. Each app's button now has a dot while it has a window open (also
    said in its accessible name), and the badge sits on the Notifications button.
- Checks: `./scripts/verify.sh --full` with SwiftShader (all nine);
  `NOA_WEB_DIST=apps/web/dist ./apps/web/tests/run.sh` (parity 4/4, and 13/13 on each
  backend). Each new test failed with only its fix taken out.
- Not verified: a real GPU window, macOS and Windows, a screen reader, touch input,
  the MSRV toolchain. A palette left open while the window is resized keeps the width it
  opened with.

### Trial: run the Web parity test after any change to a header or status line

- Evidence (2026-12-05): the catalog's new header put the search box at the right end,
  beside the renderer's name. "BrowserWebGpu" is longer than "Gl", so the box moved and
  `render.e2e.mjs` failed on 3,691 pixels outside the strip it leaves out. The box now
  sits next to the title.
- Apply when a change touches a screen's header or anything laid out beside text that
  differs between builds; keep such text at an end with nothing after it.

### Trial: look at every overlay at the narrowest width the demo is checked at

- Evidence (2026-12-05): the catalog at 390 px looked right until the palette opened;
  its fixed 560 px ran off the screen. Screens were checked closed, not with their
  overlays open.
- Apply when changing layout for narrow windows: open each overlay the screen opens
  (palette, drawer, menus) at that width before calling it done.

## Run: 2026-12-01 (bug sweep)

- Baseline: `d7d4c5d` (`main`). `./scripts/verify.sh` before any change: fmt and Clippy
  passed, `test` stopped on the first regression test of this run, `gpu` failed for want
  of an adapter (it passes with SwiftShader, see above). 892 workspace tests passed.
- Scope: every crate and the demo, read by area (text editing, data widgets, parsers
  and formats, scene and renderers, tree and controls, platform and demo, then the
  overlays and the rest), each candidate reproduced by a test that failed before its fix.
- After the first round: `./scripts/verify.sh --full` passed all nine checks (944 workspace tests, 50
  renderer tests with 19 GPU ones on SwiftShader, both wasm Clippy builds, the three
  benchmarks); rustdoc builds without warnings; every "Run only this feature" command in
  feature-map.md runs at least one test.
- After the second round (below): `./scripts/verify.sh --full` passed all nine checks
  again, with 953 workspace tests; rustdoc builds without warnings.
- Ledger (resolved unless noted; each fix has its regression test):
  - B1 text made after `load_font` reused tofu layouts.
  - D1 chart axis label past a fixed range; D2 1.25M shown as 1.2M; D3 undo focused a
    hidden column; D4 group total "-0"; D5 reading `RemoteRows` cells fetched every page.
  - F1 VT ?1049 restored the alternate screen's saved cursor; F2 emoji one column wide;
    F3 recordings with escaped characters unreadable; F4 SGR colon sub-parameters;
    F5 REP ignored; F6 `!important` custom property dropped; F7 recording times rounded
    across the double-click interval; F8 DCS/APC set the title; F9 escapes printed;
    F10 outline titles with line breaks lost their state; F11 locale extensions read as
    regions; F12 date arithmetic overflow.
  - C1 window manager reused a closed window's drag frame; C2 drags and presses
    survived capture loss (disable / hide) in about 25 widgets; C3 date picker typed
    day bounded by the old month; C4 empty menu ArrowDown panic; C5 slider page keys
    did not move with ticks; C6 tab view press after close panic; C8 coinciding range
    knobs stuck, 1e9 rounding overflow.
  - T1 find Replace stalled inside a grapheme; T2 secure field word deletion; T3 combo
    box list reopened after accept; T4 replacements joined typing's undo step; T5 a
    cancelled composition's kana became a later reading (keys only: an insert without a
    key after a cancel cannot be told from a commit); T6 combo completion with İ.
  - R1 PDF span alpha leaked; R2 PDF icons in SVG colors; R3 subtree layout resolved
    parent percentages against the node; R4 PDF negative rectangles; R5 zero-size SVG
    shapes drawn; R6 SVG style lost to attributes; R7 stale golden diff image.
  - P1 AltGr on the Web; P2 Ctrl+Super taken as Cmd; P3 view state lost on one
    non-UTF-8 byte; P4 inspector stale target; P5 `Pty::write` froze the event loop;
    P6 style sheet edits missed on coarse clocks; P7 `Pty` drop left jobs running.
  - DOC broken intra-doc links; a relative path in feature-map.md.
  - Second round (after review and a sweep of the overlays and the rest): RV1 a range
    knob dragged into the other moved it (from the C8 fix); RV2 a failed descriptor
    clone left the terminal's program unreaped (from the P5 fix); RV3 another button
    pressed mid-drag made a window jump (from the C1 fix); RV4 Option on a Mac browser
    may be reported as AltGraph (from the P1 fix); AH1 an anchor nav without anchors
    panicked; AH2 Shift+Tab could not leave a recording shortcut recorder; AH3 tooltips
    and hover cards outlived their removed or hidden widget; AH4 slider, stepper and
    level panicked on bounds the wrong way around or NaN; AH5 a panel held against
    the window edge lost its grab point; AH6 save dialogs offered `bashrc` for
    `.bashrc` and an empty extension for `archive.`.
  - Not bugs: C7 shortcuts to hidden targets (the demo relies on it); T7 `set_text`
    of the same text (documented now); Ctrl+Super matching Ctrl shortcuts (pinned by a
    test); Editable selection drag after capture loss (focus loss ends it).
  - Open, needs macOS: P8 files dragged in from Finder are dropped at (0, 0) when the
    pointer left the window before (winit's macOS drag events carry no position). Fix
    by asking AppKit for the pointer position on `HoveredFile` / `DroppedFile`, then
    check a drop on a `FileDropZone` away from the top left corner on a Mac.
- Not verified here: the desktop demo in a window on a real GPU, macOS and Windows
  builds, the Web build in a browser, the MSRV toolchain. The new code for the Web
  (AltGr) was built by the wasm Clippy checks only.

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
  Resolved in the 2026-12-01 bug sweep (B1).
- Text editing and table keyboard handlers still infer Apple Command from the currently
  held modifiers in some places despite `command_is_meta` being available. Resolved in
  the 2026-12-01 bug sweep (P2).
