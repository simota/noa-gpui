# Architecture of noa-gpui

Current architecture, enforced invariants, and cross-platform bridges of `noa-gpui`. For per-feature source files, tests, and targeted commands, see [feature-map.md](feature-map.md). For CSS-like styling, see [styling.md](styling.md). For historical per-phase and per-issue (#1–#16) decision logs, see [decisions-archive.md](decisions-archive.md).

- **Target platforms:** Windows / macOS / Linux / Web (WebGPU & WebGL2). iOS and Android are out of scope.
- **Design principles:**
  1. Separate GPU abstraction from UI drawing commands (`DisplayList`).
  2. Treat WebGL2 as the renderer's lowest common denominator (`conventions.rs` enforces it).
  3. Keep layout, text shaping, and draw caching independently optimizable.

## Contents

- [1. Technology Stack](#1-technology-stack)
- [2. GPU Backends per Platform](#2-gpu-backends-per-platform)
- [3. Platform Bridges](#3-platform-bridges)
- [4. Rust Workspace Layout](#4-rust-workspace-layout)
- [5. Renderer Internals](#5-renderer-internals)
- [6. Widget Tree, Incremental Updates, and Core Invariants](#6-widget-tree-incremental-updates-and-core-invariants)
- [7. Cargo Features and Web Build Strategy](#7-cargo-features-and-web-build-strategy)
- [8. wgpu Initialization, Lifecycle, and Caching](#8-wgpu-initialization-lifecycle-and-caching)
- [9. Performance Measurements](#9-performance-measurements)
- [Cross-Platform Appendices](#appendix-desktop-ime-support)

---

## 1. Technology Stack

Only 2D GPU/CPU rendering, the widget tree, and small OS bridges are built in-house. Versions below match root `Cargo.toml` (workspace `0.5.2`, MSRV Rust `1.90`):

| Layer | Technology | Role |
| --- | --- | --- |
| GPU abstraction | `wgpu` 30.0.1 | Shared across Desktop and Web (WebGPU / WebGL2) |
| Windowing & input | `winit` 0.30.13 | OS windows, input events, and frame lifecycle |
| 2D rendering | Custom `noa-gpui-render-wgpu` + `SoftwareRenderer` + `PdfDocument` | Instanced SDF quads/shapes/gradients/shadows, images, icon atlas, backdrop blur, CPU fallback, vector PDF |
| Text shaping | `cosmic-text` 0.19.0 + `glyphon` 0.12.0 | Shaping, rich spans, incremental paragraph `retext`/`rewrap`, glyph atlas (bundles Inter) |
| Layout | `taffy` 0.15.1 | Flexbox / Grid with layout boundaries |
| Accessibility | `accesskit` 0.25.2 + `accesskit_winit` 0.34.2 + Web ARIA mirror | Desktop OS assistive APIs and Web canvas fallback ARIA |
| OS integration (desktop) | `arboard` 3.7, `tray-icon` 0.25.1, `ksni` 0.3.7 (Linux), `rfd` 0.16, `objc2`/`objc2-app-kit` (macOS), `wry` 0.57.3 | Clipboard, menus/tray, file dialogs, macOS IME/titlebar, embedded WebView |

---

## 2. GPU Backends per Platform

| Platform | Preferred backend | Fallback |
| --- | --- | --- |
| Windows | Direct3D 12 | Vulkan |
| macOS | Metal | — |
| Linux | Vulkan | OpenGL |
| Web | WebGPU | WebGL2 |

### WebGL2 as the Lowest Common Denominator

The strictest rendering constraint is WebGL2. All core rendering stays within WebGL2 so Desktop, WebGPU, and WebGL2 share one renderer:

- No compute shaders (`@compute`, `ComputePipeline`, `ComputePass`).
- No storage buffers or storage textures (`var<storage`, `texture_storage_`, `BufferBindingType::Storage`, `BindingType::StorageTexture`).
- Device limits start from `wgpu::Limits::downlevel_webgl2_defaults()` with `required_features: wgpu::Features::empty()`.
- No `first_instance`: instance buffers are bound as byte-offset slices.
- **Mechanically enforced** by `the_renderer_stays_within_webgl2` in `crates/ui-core/tests/conventions.rs`.

---

## 3. Platform Bridges

Most UI, layout, and rendering code is platform-independent; OS and browser differences are confined to small bridges in `noa-gpui-platform`:

- **Desktop IME (`winit` + `crates/ui-platform/src/ime_macos.rs`):** `winit` supplies standard IME events on Windows, macOS, and Linux. On macOS, `ime_macos.rs` swizzles `NSTextInputClient` queries onto winit's view using `ImeContext` (selected range, substring for range, character under point, first rect for range) so Japanese reconversion and candidate-window placement work accurately. See [Appendix: Desktop IME Support](#appendix-desktop-ime-support).
- **Web IME (`crates/ui-platform/src/{web_text,web_ime}.rs`):** winit 0.30's Web backend emits no IME events, so a hidden DOM `textarea` handles keyboard and IME composition while a text widget is focused. See [Appendix: Web IME Support](#appendix-web-ime-support).
- **Custom Window Title Bar (`crates/ui-platform/src/titlebar.rs`):** Configured via `AppOptions::titlebar` and `WindowRequest::titlebar`. On macOS, repositions the close/minimize/zoom traffic-light buttons after resize, full-screen transitions, and key-window changes.
- **Accessibility:** Desktop uses `accesskit_winit` (`crates/ui-platform/src/accessibility.rs`); Web mirrors `TreeUpdate` as ARIA elements inside `<canvas>` (`crates/ui-platform/src/{web_aria,web_a11y}.rs`). See [Appendix: Web Accessibility Support](#appendix-web-accessibility-support).
- **Embedded WebView (`widgets/webview.rs`, `crates/ui-platform/src/{webview,webview_native,webview_web}.rs`):** Places an OS web view (`wry`: WKWebView on macOS, WebView2 on Windows, WebKitGTK on Linux X11 behind the `webview-linux` feature) or an `<iframe>` on Web over the widget's visible bounds.
- **An app on another machine (`crates/ui-platform/src/remote/`, macOS and Linux):** `App::serve` runs an app without a window for the `RemoteScreen` of a window elsewhere. See [Appendix: An App Shown on Another Machine](#appendix-an-app-shown-on-another-machine).
- **Files, Clipboard, and View State:** Content-based `FileTransfer` works identically on desktop and Web; Web clipboard routes through browser clipboard events; `ViewState` persists to disk on desktop (`App::autosave_view_state`) and `localStorage` on Web (`App::autosave_view_state_in_browser`). See the appendices below.

---

## 4. Rust Workspace Layout

The workspace has six library crates under `crates/` and three app crates under `apps/` (`demo`, `desktop`, `web`). Individual module and test locations are maintained in [feature-map.md](feature-map.md) (checked mechanically by `conventions.rs`).

| Crate | Path | Responsibility |
| --- | --- | --- |
| `noa-gpui-scene` | `crates/ui-scene` | GPU-independent `DisplayList`, `DrawCommand`, `BoxShadow`, `Clip`, order-preserving `Batcher`, SVG path parsing/rasterization (`vector`) |
| `noa-gpui-text` | `crates/ui-text` | Text shaping (`TextStore`), rich text spans (`create_rich`), incremental `rewrap` / `retext`, bundled Inter font |
| `noa-gpui-layout` | `crates/ui-layout` | Taffy Flexbox/Grid adapter, layout boundaries (`is_boundary` / `compute_subtree`), parent-relative `position: absolute` |
| `noa-gpui-core` | `crates/ui-core` | Arena `UiTree`, events, hit testing, focus, dirty flags, themes, overlays, animation, Noa Style, `ViewState`, recording, inspector, kana helpers, and all built-in widgets |
| `noa-gpui-render-wgpu` | `crates/ui-render-wgpu` | wgpu renderer (Quad/Image/Text/Icon/Backdrop), `OffscreenRenderer`, `SoftwareRenderer` (CPU fallback), PNG/golden comparison, and vector `PdfDocument` |
| `noa-gpui-platform` | `crates/ui-platform` | winit app shell, windows, titlebar, input, desktop/Web IME, clipboard, accessibility, system menus/tray, file dialogs/transfers, `Pty`, `WebView`, `Headless`, `StyleSheetWatcher`, inspector overlay; re-exports the library crates |

### Dependency Direction

Dependencies flow strictly one way (checked against `Cargo.toml` by `crates/ui-core/tests/architecture.rs`):

```mermaid
flowchart TD
    core["noa-gpui-core<br/>Widget Tree, State, Event"]
    layout["noa-gpui-layout<br/>Taffy"]
    text["noa-gpui-text<br/>cosmic-text"]
    scene["noa-gpui-scene<br/>GPU-independent Display List"]
    render["noa-gpui-render-wgpu<br/>GPU Buffer, Shader, Texture"]
    platform["noa-gpui-platform"]

    core --> layout --> scene
    core --> text --> scene
    core --> scene
    render --> text
    render --> scene
    platform --> core
    platform --> render
    platform --> text
    platform --> scene
```

- `noa-gpui-core` and below stay strictly free of GPU (`wgpu`, `glyphon`) and windowing/Web (`winit`, `raw-window-handle`, `web-sys`, `wasm-bindgen`) dependencies.
- `wgpu` and `glyphon` live only in `noa-gpui-render-wgpu`; `winit`, `accesskit_winit`, and `raw-window-handle` live only in `noa-gpui-platform`.

---

## 5. Renderer Internals

- **Display List (`noa-gpui-scene`):** `DrawCommand` (`Quad`, `Shape`, `Shadow`, `Image`, `Icon`, `Text`, `Backdrop`, `PushClip`, `PopClip`) carries no GPU handles. Draw order is semantic.
- **Order-preserving batching (`noa-gpui-scene::batch`):** Commands join an earlier batch of the same kind only when they do not overlap any intervening batch (checked on a 32 px uniform grid). `Backdrop` commands act as hard batching boundaries.
- **Pipelines (`crates/ui-render-wgpu/src/`):**
  - **Quad (`quad.wgsl`):** Instanced SDF rounded rectangles, borders, shapes (round-capped lines, triangles, stars, arcs, sRGB-interpolated linear gradients), and closed-form Gaussian soft box shadows (`BoxShadow`, `PaintCx::box_shadow`).
  - **Image (`image.wgsl`) & Vector Icon Atlas (`icon.wgsl`, `icons.rs`):** Texture quads and CPU-rasterized SVG coverage masks packed into one atlas per pixel size.
  - **Images that change (`images.rs`):** `Renderer::update_image` writes a part of a texture and `replace_image` all of it; a new size makes a new texture under the same `ImageId`. Nothing is prepared again, so a changed image costs its upload and a presented frame. Screens do this in `Screen::update_images`, which runs first in every frame (`crates/ui-platform/src/frame.rs`).
  - **Text (`glyphon`):** Shared glyph atlas with one `TextRenderer` per batch to preserve z-order between text and shapes; renders plain and rich text span colors.
  - **Backdrop (`backdrop.wgsl`, `backdrop.rs`):** When a frame has background blur, renders to an offscreen texture, splits passes at each blur, downscales 2×, applies separable Gaussian blur (within WebGL2), and composites inside the rounded shape.
- **Clipping:** Rectangular clips use wgpu scissor rects (nested intersections).
- **Alternate backends for the same `DisplayList`:**
  - **`SoftwareRenderer` (`software.rs`):** CPU renderer matching GPU SDF/blending/shadows for headless and GPU-less environments (`Headless`, `--snapshot`).
  - **`PdfDocument` (`pdf.rs`):** Zero-dependency vector PDF output (desktop & Web) emitting shapes, gradients, vector icons (`VectorIcon::layers`), glyph outlines via swash, and Flate-stored images.

---

## 6. Widget Tree, Incremental Updates, and Core Invariants

### Incremental Updates (Three Stages)

`UiTree` stores `Box<dyn Widget>` in an arena with generational IDs and tracks three dirty flags:

| Dirty Flag | Work performed | Example |
| --- | --- | --- |
| `Layout` | Partial Taffy layout inside the nearest `LayoutTree::is_boundary` (full tree on insert/remove/resize); Taffy rounding disabled to avoid O(N) walks | Text length or container size changes |
| `Paint` | Regenerate only that widget's local `DrawCommand`s | Hover color or selection changes |
| `Composite` | Translate/fade cached commands into `DisplayList`; binary-search culls offscreen children when ordered monotonically | Scrolling or opacity animation |

- **Idle = 0 FPS:** When nothing changed, `UiTree::prepare` returns `None` and no frame is rendered. Animations run only for visible widgets (`UiTree::is_visible`).
- **Virtualization:** `TableView`, `OutlineView`, `CollectionView`, `BrowserView`, and `LogView` do not create per-row widgets; they draw only visible rows and keep text layouts only for the last painted rows (`TextCache`).

### The end of a press (`Event::CaptureLost`)

A widget that calls `EventCx::capture_pointer()` and does not release it itself (`EventCx::release_pointer`) receives `Event::CaptureLost` as soon as the capture ends — whether by pointer release (after `PointerUp`), disabling or hiding the widget or an ancestor, moving it to another tree (`take_subtree`), another widget capturing the pointer, or the end of a drag. `CaptureLost` is delivered once before the next input event, animation frame, or layout pass.

- Every widget that holds press or drag state clears it on `Event::CaptureLost` (internal helpers such as `Scroller` receive it forwarded).
- **Mechanically enforced** by `pointer_captures_end_on_capture_lost` in `crates/ui-core/tests/conventions.rs`, with no exceptions.

### Widgets that take text

Text is typed into many widgets besides the text fields: a rename in `OutlineView`, a cell of `TableView`, the search of a `Toolbar`. They share `Editable` (`crates/ui-core/src/widgets/editable.rs`: editing, composition, selection by pointer), and `SingleLine` on top of it, which scrolls one line to its caret in a field that is the whole widget or a rectangle inside it (the `_in` methods). Each rule has one owner:

| Rule | Owner |
| --- | --- |
| While an input method composes, every key is its own: no widget and no shortcut gets it | `UiTree::dispatch`, which asks the widget with the keys whether its `Widget::ime_context` has a `composition` |
| A drag over the text ends with the pointer capture | `Editable::event` on `Event::CaptureLost` |
| A composition ends uncommitted when the focus leaves, or when another part of the widget takes the keyboard (the widget sends the event then) | `Editable::event` on `Event::FocusChanged(false)` |
| Where the text of a field is drawn, clipped and hit, and how far it is scrolled | `SingleLine`, given the field's rectangle |

A widget that holds an `Editable` forwards it `FocusChanged(false)`, `CaptureLost`, and the pointer, key, text and composition events meant for it. It answers `text_input_area`, `ime_context`, `cursor` and `accessibility` from it, and never asks whether a composition is under way before it acts on a key.

- **Mechanically enforced** by `crates/ui-core/tests/text_input.rs`, which runs each shared rule over every such widget, and by `every_text_input_is_held_to_the_shared_rules` in `conventions.rs`: a widget that answers `text_input_area` and is not in that list fails.

### Text Shaping, Rich Text, and Incremental Editing

- **Rich text rendering:** `TextStore::create_rich` shapes one layout with per-span `TextSpan` styles (color, weight, slant, background, underline); widgets draw it with `PaintCx::rich_text` (demonstrated in `apps/demo/src/catalog/text.rs`, `"Rich text"`). Multi-line `TextView` editing itself remains plain text.
- **Incremental rewrap & retext:** `TextStore::rewrap` preserves shaped glyphs when only wrap width changes; `TextStore::retext` keeps untouched paragraphs (`BufferLine`) on edits so editing a 10,000-line `TextView` drops from ~440 ms to ~2 ms per keystroke (`crates/ui-text/tests/retext.rs`). `TextEditor` undo entries store only the replaced byte slice.

### Styling, View State, and Inspection

- **Noa Style:** Typed CSS subset (`crates/ui-core/src/styling.rs`, [styling.md](styling.md)); custom widgets that paint their own styled box return `true` from `Widget::paints_style_box` and read `PaintCx::styling`.
- **View State:** `UiTree::set_autosave_name` + `Widget::save_state` / `restore_state` serialize user layout state (table column widths, sort, visibility and order, `SplitView`, `TabView`, `DisclosureGroup`, `OutlineView`, `ScrollView`, and `InnerWindow` position, size, and maximization) to `ViewState`.
- **Inspector & Recording:** `App::inspector(true)` (⇧⌘I / Ctrl+Shift+I) renders a separate overlay `UiTree` via `UiTree::inspect` and `StyleSheet::matching_rules`. `UiTree::start_recording` / `noa_gpui_platform::replay` / `check_golden` record, replay, and pixel-diff sessions.

### Other Enforced Conventions (`crates/ui-core/tests/conventions.rs`)

- No `#[allow(...)]` / `#[expect(...)]` (`no_lint_is_silenced`) and no `#[ignore]` (`no_test_is_ignored`).
- Every public widget in `crates/ui-core/src/widgets/` must be referenced in `crates/ui-core/tests/` and `apps/demo/src/catalog/` (`every_public_widget_is_tested_and_in_the_catalog`).
- `docs/feature-map.md`, `README.md` version, `docs/styling.md` `theme(role)` names, and Markdown links/anchors are checked automatically by `conventions.rs`.
- Commit subjects follow Conventional Commits with optional crate scope (`scripts/check-commits.sh`).

---

## 7. Cargo Features and Web Build Strategy

External apps depend only on `noa-gpui-platform` (`version = "0.5.2"`), enabling exactly one backend feature per build:

- **Desktop:** `features = ["native"]` (on Linux X11 with native WebKitGTK `WebView`, use `features = ["webview-linux"]`, which implies `native`).
- **Web (`wasm32-unknown-unknown`):** Two separate Wasm builds (`webgpu` and `webgl2`, built by `./apps/web/build.sh`).

```mermaid
flowchart TD
    loader["Web Application Loader<br/>(GPU support detection in JavaScript)"]
    webgpu["webgpu.wasm<br/>preferred"]
    webgl2["webgl2.wasm<br/>fallback"]

    loader -- "Adapter acquired and initialized" --> webgpu
    loader -- "WebGPU unavailable" --> webgl2
```

The loader confirms actual WebGPU adapter acquisition and initialization before using `webgpu.wasm`, recreating the canvas and falling back to `webgl2.wasm` on failure.

---

## 8. wgpu Initialization, Lifecycle, and Caching

| Setting | Current policy |
| --- | --- |
| Required Features | `wgpu::Features::empty()` |
| Required Limits | `wgpu::Limits::downlevel_webgl2_defaults()` |
| Shaders / Present Mode / MSAA | WGSL / FIFO (VSync) / MSAA 1 / Frame Latency 2 |
| Surface Format | Prefer an sRGB surface format; if none is offered (WebGPU canvas), configure the matching sRGB `view_formats` (`surface_formats`, `GpuContext::view`) |

- **Lifecycle:** Surface loss reconfigures only the surface; device loss rebuilds pipelines and textures.
- **Draw-side caching:** `DisplayList` and `TextLayouts` carry revision counters; unchanged frames skip batching, buffer uploads, and text preparation. Instance buffers grow by doubling and are reused in place (`FrameStats::buffer_allocations` verifies 0 steady-state allocations).
- **Glyph Atlas:** glyphon separates monochrome (R8) and color emoji (RGBA8), grows from 256 px up to `GpuOptions::max_texture_size` (returning `RenderError::TextPrepare` rather than exceeding the limit), and shrinks via `Renderer::trim_caches`.

---

## 9. Performance Measurements

### Phase 4 Measurements

Measured on an Apple M1 Pro (`--release`):

| Measurement | Scale | Phase 2 p95 | Phase 4 p95 |
| --- | --- | --- | --- |
| `UiTree::prepare` (scroll only) | 10,000 rows | 0.10 ms | 0.002 ms |
| `UiTree::prepare` (scroll + update 1 row) | 10,000 rows | 4.38 ms | 0.013 ms |
| `UiTree::prepare` (scroll + update 1 row) | 50,000 rows | — | 0.012 ms |
| Whole-demo CPU time (Desktop / Metal) | 10,000 rows | 7.77 ms | 1.93 ms |
| Whole-demo CPU time (Desktop / Metal) | 50,000 rows | — | 1.86 ms |
| Whole-demo CPU time (Chrome / WebGPU) | 50,000 rows | — | 0.50 ms |
| Whole-demo CPU time (Chrome / WebGL2) | 50,000 rows | — | 2.10 ms |

Full GPU repaint (`cargo bench -p noa-gpui-render-wgpu --features native --bench gpu_frame`, 2560×1600, changing every frame): 1,500 widgets = CPU prep p95 0.75 ms / GPU p95 1.84 ms; 5,000 widgets = CPU prep p95 2.09 ms / GPU p95 2.50 ms. Unchanged frames take < 0.001 ms.

Three CPU benchmarks fail if any frame exceeds 16 ms: `table` (100,000 rows, max ≤ 1.1 ms on Apple Silicon), `desktop` (20 windows × 500 widgets, drag p95 0.19 ms, resize p95 1.0 ms), and `text_view` (10,000 lines, keystroke p50 ~2 ms after `TextStore::retext`).

---

## Appendix: Desktop IME Support

Desktop text widgets use `Event::Composition { text, cursor }` (empty `text` ends composition), `Event::Text` (IME commits and ordinary character input), and `Event::KeyDown` (navigation/deletion).

- **Positions:** Caret and composition cursors are UTF-8 byte offsets aligned on grapheme cluster boundaries (`unicode-segmentation`).
- **Caret during composition:** macOS sends `(n, n)` while typing and the selected clause range (e.g. `(0, 9)`) during conversion; the selected clause gets a thick underline.
- **Enabling IME:** `set_ime_allowed(true)` is active only while the focused widget returns `Widget::text_input_area` (disabled for read-only fields, `SecureTextField`, and buttons), and `set_ime_cursor_area` positions the candidate window.
- **macOS `NSTextInputClient` bridge (`crates/ui-platform/src/ime_macos.rs`):** Replaces `NSTextInputClient` methods on winit's view once so AppKit can query selected range, substring, character index under a point, and candidate rect from the focused widget's `ImeContext` (enabling reconversion and accurate candidate placement).
- **Font fallback:** `FontOptions::default()` uses the OS locale (e.g. `ja-JP`) so shared CJK characters pick Japanese glyph forms.
- **Text editing:** Selection ranges, horizontal scrolling, undo/redo, clipboard, and `TextField::capture_reading` (furigana) are shared via `TextEditor` / `Editable` and `noa-gpui-core::kana`.

## Appendix: Web IME Support

winit 0.30's Web backend reports no IME events (`set_ime_allowed` and `set_ime_cursor_area` do nothing there), so on the Web a hidden DOM `textarea` takes keyboard and IME input while a text widget has focus.

- **Split:** `crates/ui-platform/src/web_text.rs` turns DOM keyboard, `input`, and composition events into `Event::KeyDown` / `Event::Text` / `Event::Composition` with no DOM types (tested on desktop). `crates/ui-platform/src/web_ime.rs` (wasm32 only) owns the `textarea`, its listeners, and the queue drained after a `Waker` nudge.
- **Focus:** While `Widget::text_input_area` returns an area, the `textarea` is focused and placed at the caret. Because winit focuses the canvas on pointer press, focus is restored after dispatch; when no text widget is focused, focus returns to the canvas.
- **Preventing double input:** Text keys are not `preventDefault`ed (`insertText` delivers them); composed text commits only on `compositionend` (skipping `insertCompositionText` / `insertFromComposition`); IME keys (`isComposing`, keyCode 229, `Process`) produce nothing; named keys and shortcuts are `preventDefault`ed.
- **Composition cursor:** `compositionupdate` carries only the string, so the cursor sits at the end with no clause highlight.
- **Not verified automatically:** Real browser IME input is not covered by automated tests; `web_text.rs` translation is tested on desktop.

## Appendix: Web Accessibility Support

AccessKit has no Web adapter, so on the Web the same `TreeUpdate` sent on desktop is mirrored as ARIA elements.

- **Split:** `crates/ui-platform/src/web_aria.rs` diffs `TreeUpdate` into DOM operations with no DOM types (tested on desktop). `crates/ui-platform/src/web_a11y.rs` (wasm32 only) applies them.
- **DOM placement & mapping:** Elements live as `<canvas>` fallback content (`div`s with ARIA roles, `aria-label`/`aria-valuetext`, `aria-labelledby`, `aria-*` states, and `tabindex="-1"` for focusable/clickable nodes so events bubble to the canvas without hijacking page Tab order).
- **Focus & actions:** The canvas gets `role="application"` and `aria-activedescendant`; `focusin` uses an `Fn` closure to queue Focus actions and return DOM focus to the canvas. While editing text, the IME `textarea` carries the widget's accessible name as `aria-label`. Clicks queue `Click` actions handled through `run_accessibility_actions` in `screen.rs`.
- **Not verified automatically:** Real screen readers (VoiceOver, NVDA, JAWS) in browsers; `web_aria.rs` translation is unit-tested.

## Appendix: Web Clipboard Support

A page reads the OS clipboard without permission prompts only in a `paste` event, and writes in a `copy` / `cut` event or via `navigator.clipboard.writeText`. Because `Clipboard` is synchronous, clipboard events shuttle text around the key event ([docs/plans/web-clipboard.md](plans/web-clipboard.md)).

- **Split:** `web_text.rs` identifies clipboard shortcuts (command + C/X/V, with or without Shift for `Terminal`), holds `ClipboardText`, and turns `paste` into the paste key (no DOM types, tested on desktop). `web_ime.rs` installs `WebClipboard` in `App::with_gpu` and listens on the hidden `textarea`.
- **Copy/cut & paste:** Copy/cut keys are not `preventDefault`ed so the app updates `ClipboardText` before the browser's `copy`/`cut` event reads it (also calling `navigator.clipboard.writeText` for menu/button copies). Paste keys fire after `ClipboardText::pasted` on the `paste` event (or on key release if no `paste` event fires). A window capture-phase listener intercepts canvas clipboard shortcuts before winit's `preventDefault` and temporarily focuses the `textarea`.
- **Limits & tests:** Only `text/plain` is exchanged; reads outside a paste shortcut see the last pasted/copied text. Tested in headless Chromium by `apps/web/tests/clipboard.e2e.mjs` (via `./apps/web/tests/run.sh`).

## Appendix: Web Rendering Parity

WebGPU canvases expose only `bgra8unorm` / `rgba8unorm` (no `-srgb` surface format). Previously the WebGPU build blended in sRGB space, diverging from desktop and WebGL2 by 1.7–4.0 % of pixels ([docs/plans/webgpu-parity.md](plans/webgpu-parity.md)).

- **Fix:** `surface_formats` (`crates/ui-render-wgpu/src/gpu.rs`) selects an sRGB surface format if available, otherwise configures the first format with its sRGB counterpart in `view_formats` when `DownlevelFlags::SURFACE_VIEW_FORMATS` is supported (WebGPU supports it). `GpuContext::view` / `WindowSurface::format` render through that sRGB view.
- **Tested:** `apps/web/tests/render.e2e.mjs` compares WebGPU and WebGL2 pixels across `ui`, `minios`, `catalog`, and visual effect views (≤ 0.1 % pixels differing by > 2 levels outside the backend label). `./apps/web/tests/run.sh` builds both variants and runs all Web e2e suites on both backends (with `--use-angle=vulkan --use-vulkan=swiftshader` in headless Chromium).
- **Not covered:** Real GPUs and browsers other than Chromium.

## Appendix: Opening and Saving Files on the Desktop and the Web

The Web has no file paths, so path-based `FileDialogRequest` is desktop-only. Cross-platform screens use content-based `FileTransfer`: `Screen::take_file_transfers` requests opens/saves and `Screen::file_transfer_finished` receives `FileTransferResult`s in order.

- **Split:** `crates/ui-platform/src/files.rs` defines the types, filter/`accept`/media-type mapping, and desktop `rfd` I/O (tested on desktop). `crates/ui-platform/src/web_files.rs` (wasm32 only) triggers `<input type="file">` (within transient user activation, reading via `File.arrayBuffer` and waking the loop) and `<a download>` on a `Blob` (revoking the object URL after 60 s). `App::run_file_transfers` drives both in `about_to_wait`.
- **Tested:** `files.rs` unit tests, `the_data_grid_exports_and_imports_csv_through_file_transfers` in `apps/demo/src/catalog/mod.rs`, and `apps/web/tests/files.e2e.mjs` in headless Chromium.

## Appendix: View State on the Web

`App::autosave_view_state_in_browser(key)` stores `UiTree::view_state` (`ViewState::to_text`) in `localStorage` under `key` (same format as desktop's `App::autosave_view_state`, excluding OS window geometry).

- **Write triggers:** Written only when changed on `WindowEvent::Occluded(true)` (`visibilitychange`), `suspended` (bfcache), and `exiting` (`pagehide`). Storage refusals (private mode, full quota) are logged and ignored.
- **Demo & tests:** Each demo scene uses `noa-gpui-demo.<scene>` (`?view-state=NAME` overrides, `?view-state=off` disables). Tested by `apps/web/tests/view-state.e2e.mjs`.

## Appendix: An App Shown on Another Machine

`App::serve` (the **host**) runs an app without a window on a unix socket; `RemoteScreen` (the **viewer**) is a screen in an ordinary window that shows it and hands the input back. The goal, the conditions and the measurements are in [docs/plans/remote-display.md](plans/remote-display.md).

- **Pixels, not commands.** The host draws with `Headless` at the viewer's size and scale and sends the tiles of 64×64 pixels that changed, lossless (`codec.rs`, in the manner of QOI, then `squeeze.rs`, in the manner of LZMA; both our own). Content that moved up or down is found first and sent as a move (`moves.rs`), so a scrolled table costs its new rows. The viewer needs no fonts or images of the app.
- **Flow.** One picture is on its way at most; the next is drawn from the newest state once "taken" comes back, so a slow line skips pictures, never input. A frame whose commands equal those of the last picture is not drawn. At rest nothing is sent.
- **Input time.** Each input carries the time it had on the viewer. Double clicks and typed prefixes count by it (`UiTree::set_input_time`), and `Host::catch_up` plays the frames that lie between two inputs that arrive bunched together, so a delayed line leads to the same state.
- **Cut lines.** The host outlives its viewer for `ServeOptions::lease`. A cut releases what was pressed and composed (`UiTree::cancel_input`); the next viewer gets the whole picture. The viewer dims the picture, drops input and connects again after 0, 1, 2, … 30 s.
- **The viewer's machine** answers for the clipboard, `FileTransfer`s, alerts, the double-click interval, the appearance and the input method (`ImeContext` is sent along). The host machine's clipboard is never touched.
- **Trust.** The library neither authenticates nor encrypts: whoever can open the socket operates the app. Both sides check lengths, sizes and order before taking memory, and hang up on what does not fit.
- **Not covered.** Assistive technology on the viewer sees one picture, not the app's widgets: the accessibility tree stays on the host. Nor are other windows of the app, web views, system menus, panels for paths, sound, printing and files dropped on the window passed on.

---

For historical Phase 1/2 measurements and per-issue implementation logs (#6–#16 and post-#16 notes), see [decisions-archive.md](decisions-archive.md).
