# The OS clipboard on the Web

Status: done for Chromium (WebGL2 build). This file fixed the goal and the completion conditions before the work; results are recorded at the end.

## The wall

- **Current limit.** On the Web, copy, cut and paste never leave the page. Text copied in a noa-gpui app cannot be pasted into another app, and text copied elsewhere (cells from a spreadsheet, a line from an email) cannot be pasted into a text field or the data grid. The README sells "paste from spreadsheets" and "the same screens in the browser"; on the Web the two do not meet.
- **Cause.** (1) `UiTree` keeps its default `MemoryClipboard` on wasm32: `SystemClipboard` (arboard) exists only with `native` (`crates/ui-platform/src/app.rs`, `Graphics::new`). (2) Browsers give a page the clipboard's contents only in a `paste` event (or after a permission prompt with `navigator.clipboard.readText`), and both input paths swallow the key that would fire it: the hidden IME text area calls `preventDefault` on every shortcut (`web_text.rs`, `KeyOutcome::prevent_default`), and winit's canvas calls `preventDefault` on every `keydown` (winit 0.30 `web_sys/canvas.rs`).

## Goal

In the Web build (WebGPU and WebGL2), ⌘/Ctrl+C, ⌘/Ctrl+X and ⌘/Ctrl+V exchange text with the OS clipboard, in text widgets (the IME text area path) and in widgets that take keys through the canvas (the data grid, tables, the terminal), with no permission prompt for the user.

## Completion conditions

Each is checked in headless Chromium running the real Web build (`apps/web/build.sh` output), with keys pressed as a user would (Playwright keyboard) and the OS clipboard read and written from outside the app:

1. Text put on the clipboard outside the app is pasted into a `TextField` by Ctrl+V.
2. Ctrl+C in a `TextField` with selected text puts that text on the clipboard; Ctrl+X does too and removes it from the field.
3. Tab-separated cells put on the clipboard outside the app are pasted into the data grid by Ctrl+V on a selected cell (a 2×2 block fills 2×2 cells).
4. Ctrl+C on selected data grid cells puts them on the clipboard as tab-separated text.
5. After a paste through the canvas path, the next keys still reach the app (keyboard focus is not left in a helper element).
6. Typing, IME-free text input and other shortcuts (Ctrl+A, Ctrl+Z) behave as before in the same run.

Preserved: desktop behaviour (arboard), every existing test, the WebGL2 floor, no new crates (only `web-sys` features of the existing dependency).

## Open assumptions (to check)

- winit's Web backend hands a `keydown` to the app inside the DOM callback, so a copy made by the tree can be written to the clipboard while the key's user activation lasts.
- Chromium fires `paste` on a hidden, focused text area when Ctrl+V's default action is not prevented, including when focus is moved there in the `keydown` handler itself.

## Verification

- Unit tests (desktop) for the parts without DOM types: which keys are left to the browser, and the clipboard state that a paste event feeds.
- An end-to-end test script that builds the Web app and drives Chromium (`apps/web/tests/`), run by hand; it is not wired into `scripts/verify.sh` or CI without a maintainer's agreement (AGENTS.md).
- `./scripts/verify.sh --full`.

## Results

Design: [docs/architecture.md, "Web Clipboard Support"](../architecture.md#appendix-web-clipboard-support).

| Condition | Result | Evidence |
| --- | --- | --- |
| 1. Paste into a `TextField` | met | `clipboard.e2e.mjs`: text with Japanese, set from another page, pasted with Ctrl+V; typing goes on after it |
| 2. Copy and cut in a `TextField` | met | the same file: copy, cut (the field empties), each with both delivery paths and with each alone |
| 3. Paste cells into the data grid | met | a 2×2 tab-separated block fills North/South × Jan/Feb; undo takes it back |
| 4. Copy data grid cells | met | a 2×2 selection copies as `120\t173\n157\t210` |
| 5. Keys reach the app after a canvas paste | met | the canvas has focus again, and ArrowDown then Ctrl+C copies the next cell |
| 6. Other input unchanged | met | typing, Ctrl+A, Ctrl+Z and arrows in the same runs; a copy of nothing leaves the clipboard as it was; `web_text` unit tests |

- Negative control: the same test file against the build before the change fails every test (the field stays empty after a paste; the clipboard keeps its old text after a copy).
- Both assumptions held in Chromium: winit hands the key to the app before the browser's default action, and moving focus to the text area in the `keydown` handler makes the `paste` / `copy` event fire there.
- Found on the way and fixed separately: the ARIA mirror's `focusin` listener threw "closure invoked recursively" whenever assistive technology moved focus (an `FnMut` closure re-entered by `canvas.focus()`); a test-only field in `webview.rs` failed clippy's dead-code check.

Not verified:

- The WebGPU build in a browser: in headless Chromium (SwiftShader) it panics in the renderer (`createBuffer ... mappedAtCreation` from glyphon) before and after this change alike, so the clipboard test cannot run there. The clipboard code has no backend-specific parts, and the WebGPU build passes clippy.
- Firefox and Safari: not run. Safari's rules for clipboard events on a hidden text area and for `navigator.clipboard` are stricter; the `copy` event path is the one meant for it.
- Real OS clipboard managers: headless Chromium keeps its own clipboard; the test uses a second page as the other application.
