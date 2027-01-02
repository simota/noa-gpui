# noa-gpui

A cross-platform UI framework written in Rust, with its own 2D renderer on top of wgpu.

> **Status:** Phases 1, 2, and 4 (rendering, UI Core, optimization) and the macOS standard UI components ([#15](https://github.com/simota/noa-gpui/issues/15)) are implemented. On Desktop and the Web (WebGPU / WebGL2), the following work.
>
> - Component foundations: pointer shapes (`Widget::cursor`), themes (Flat + Vibrancy / Big Sur / Liquid Glass / Aero / Metro / Fluent 2 / Noa, light/dark, accent, increase-contrast), soft Gaussian box shadows (`PaintCx::box_shadow`), disabled state, overlays (menus, popovers, modals), animation (`reduce-motion`), focus groups & shortcuts, text selection, undo, clipboard, drag and drop, tooltips
> - Layout containers: `Container`, `StackView`, `GridView`, `GroupBox` (incl. cards), `SplitView` (incl. navigation rail), `TabView` (incl. document tabs `documents` / `add_tab` / `close_tab`), `DisclosureGroup`, `Accordion`, `Drawer` (`Sheet`), `ResizableBox`, `ScrollView`, `VisualEffectView`
> - Text & embedded views: `Label` (multi-line alignment, truncation, selection), rich text spans (`TextStore::create_rich` / `PaintCx::rich_text`), `TextField`, `SecureTextField`, `SearchField`, `TokenField`, `ComboBox`, `TextView`, `LogView`, `Terminal` (VT100/xterm; `Pty` on macOS/Linux), `WebView` (`wry` on desktop — `webview-linux` feature on Linux — or `<iframe>` on Web)
> - Buttons & values: `Button`, `Checkbox`, `RadioGroup`, `Switch`, `Disclosure`, `PopUpButton`, `PullDownButton`, `ComboButton`, `SegmentedControl`, `Slider` (incl. ranges), `Stepper`, `ColorWell`, `DatePicker` (`DateFormat`, ranges), `PathControl` (incl. breadcrumbs), `ProgressBar`, `Spinner`, `LevelIndicator`, `Image`, `SvgIcon` ([#18](https://github.com/simota/noa-gpui/issues/18))
> - Inputs, notices & navigation: `NumberInput`, `ShortcutRecorder`, `FormField`, `InlineEditableLabel`, `FindBar`, completions, furigana reading capture (`TextField::capture_reading`, `kana`), `Toast`, `NotificationBanner`, `Badge`, `Tag`, `Kbd`, `Skeleton`, `HoverCard`, `EmptyState`, `StatusBar`, `CommandPalette` (`RecentCommands`, `menu_commands`), `AnchorNav` ([#19](https://github.com/simota/noa-gpui/issues/19)–[#21](https://github.com/simota/noa-gpui/issues/21))
> - Data display: `TableView` (virtualized 100k+ rows, data grid editing/undo/fill/CSV-TSV `TableText`, find & replace in cells (`TableView::find` via `drive_find`), selection totals (`CellSummary`), multi-column sort (Shift+click, `sort_keys`), columns moved by dragging their headers (`reorderable_columns`, `column_order`), column chooser, filtering `set_filter_text` / `set_filter`, filtering a column by its values from its header (`value_filters`, `set_hidden_values`), grouping `Grouping::by` / `GroupedData` / `Aggregate`, paged `RemoteRows`), `OutlineView` (sidebar, drag reorder), `CollectionView`, `BrowserView`, `RuleEditor`, `PropertyGrid`, `DescriptionList`, `Chart` (line, bar, stacked bar, sparkline), `FileDropZone` ([#22](https://github.com/simota/noa-gpui/issues/22), [#23](https://github.com/simota/noa-gpui/issues/23))
> - Menus, overlays & inner windows: context menus, `MenuBar`, `Toolbar`, `Alert`, `Sheet`, `Popover`, `Panel`, color/font panels, `Desktop` / `InnerWindow` / `WindowManager` ([#16](https://github.com/simota/noa-gpui/issues/16))
> - Styling & view state: CSS-like **Noa Style** (`App::watch_stylesheet` / `--stylesheet`, [docs/styling.md](docs/styling.md)) and persistent **`ViewState`** (`UiTree::set_autosave_name`, `Widget::save_state` / `restore_state` — incl. `InnerWindow` position, size, and maximization; desktop `App::autosave_view_state`, Web `App::autosave_view_state_in_browser` in `localStorage`)
>
> On desktop, the following are also supported:
>
> - IME (Japanese input, including macOS `NSTextInputClient` reconversion in `ime_macos.rs`), custom title bars (`AppOptions::titlebar` / `titlebar.rs`), OS clipboard, multiple windows, AccessKit accessibility, macOS menu bar & system tray (`tray-icon` / Linux `ksni`), path-based OS file dialogs (`FileDialogRequest`)
> - Windowless rendering (`Headless` with GPU offscreen and CPU `SoftwareRenderer` fallback), input recording/replay & golden image diff (`App::record_input`, `replay`, `check_golden`), and the live Inspector (`App::inspector(true)`, ⇧⌘I / Ctrl+Shift+I)
>
> Cross-platform on Desktop and the Web:
>
> - **Web accessibility:** AccessKit tree mirrored as canvas ARIA elements ([docs/architecture.md](docs/architecture.md), "Web Accessibility Support").
> - **PDF output:** Zero-dependency vector `PdfDocument` (File › Export as PDF… via `FileTransfer`; desktop `--snapshot=FILE.pdf`).
> - **Opening & saving files:** Content-based `FileTransfer` / `FileTransferResult` (`Screen::take_file_transfers` / `file_transfer_finished`) uses OS panels on desktop and browser file chooser / downloads on the Web ([docs/architecture.md](docs/architecture.md), "Opening and Saving Files on the Desktop and the Web").
> - **Web clipboard & IME:** ⌘/Ctrl+C/X/V exchange text with the OS clipboard ([docs/architecture.md](docs/architecture.md), "Web Clipboard Support"); Web IME uses a hidden textarea ([docs/architecture.md](docs/architecture.md), "Web IME Support"). iOS and Android are not supported.

## Who it is for

noa-gpui is for dense desktop applications written in Rust — admin consoles, data tools, developer tools, and in-house business software — that should also run in the browser from the same code.

- **Components for data-heavy work, built in.** A data grid with per-cell editing, range selection, paste from spreadsheets, undo, find and replace, totals of the selected cells, and CSV / TSV import and export; sorting by several columns; filtering a column by picking its values, with the number of rows of each, from its header; columns moved into the order a person wants by dragging their headers, and kept between runs; a table that keeps every frame under 16ms at 100,000 rows (checked in CI by `cargo bench -p noa-gpui-core --bench table`); rows grouped by a column with totals, and rows loaded from a server a page at a time; a command palette, an inspector, a rule editor, and view state that is saved and restored between runs.
- **WebGL2 as the floor.** The renderer needs no Compute Shaders or Storage Buffers, so the same screens draw on WebGPU and on WebGL2 browsers, pixel for pixel (`apps/web/tests/render.e2e.mjs` compares the two builds). Some platform features are still desktop-only (see the status above).
- **Japanese input from the start.** IME composition is part of the text widgets' event model, not an afterthought, on the desktop and the Web. Forms can take the reading of a name from the IME for its furigana field.
- **Testable without a window.** `Headless` renders a widget tree or a screen to PNG, on the CPU when there is no GPU; input recorded from a real session can be replayed and the result compared with a saved image, and widgets are tested by sending events to a `UiTree`.
- **Styled with CSS-like sheets**, reloaded on save, rather than a separate UI language. An inspector shows which rules shape the widget under the pointer.
- **Printable.** A screen's display list can be written as a vector PDF page.

It is not aimed at games, immediate-mode tool panels, or mobile apps.

## Target platforms

| Platform | Preferred GPU backend | Fallback |
| --- | --- | --- |
| Windows | Direct3D 12 | Vulkan |
| macOS | Metal | — |
| Linux | Vulkan | OpenGL |
| Web | WebGPU | WebGL2 |

iOS and Android are not targets (they were dropped from the targets on 2026-11-12).

## Design principles

1. Separate the GPU abstraction from the UI drawing commands (Display List).
2. Treat WebGL2 as the lowest common denominator, so that WebGPU-specific extensions can be added later.
3. Allow layout, text processing, and the render cache to be optimized independently of each other.

Only GPU rendering is built in-house; text shaping and layout use mature libraries. Text input (IME) and accessibility differ widely between OSes, so they are confined to a small Platform Bridge.

## Tech stack

| Layer | Technology |
| --- | --- |
| GPU abstraction | [wgpu](https://github.com/gfx-rs/wgpu) |
| Windows and input | [winit](https://github.com/rust-windowing/winit) |
| 2D rendering | Custom wgpu renderer (SDF rounded corners + Instanced Rendering) |
| Text | [cosmic-text](https://github.com/pop-os/cosmic-text) + [glyphon](https://github.com/grovesNL/glyphon) |
| Layout | [taffy](https://github.com/DioxusLabs/taffy) |
| Accessibility | [AccessKit](https://github.com/AccessKit/accesskit) + a Web-specific implementation |
| OS integration (desktop) | [tray-icon](https://github.com/tauri-apps/tray-icon) (menu bar and tray), [rfd](https://github.com/PolyMeilex/rfd) (file dialogs) |

## Structure

| crate | Role |
| --- | --- |
| `crates/ui-scene` | GPU-independent Display List, Clip, order-preserving batching, vector icons (SVG path parsing and rasterization, and their paths for vector output) |
| `crates/ui-text` | Text shaping with cosmic-text and retention of layouts (bundles Inter) |
| `crates/ui-layout` | Adapter for Taffy (Flexbox / Grid) |
| `crates/ui-core` | Widget Tree (an Arena with Generational IDs), events, Hit Testing, Focus, Dirty Flags, themes, overlays, animation, text editing, drag and drop, accessibility, tooltips, input recording and replay, inspection (`UiTree::inspect`), kana helpers, and the parts corresponding to macOS standard components |
| `crates/ui-render-wgpu` | Three pipelines (Quad / Image / Text), the vector icon atlas, background blur, GPU initialization, windowless rendering (GPU offscreen, and CPU rendering for environments without a GPU), PNG export and comparison with golden images, and vector PDF output |
| `crates/ui-platform` | The winit application. Windows, input translation, the frame loop, multiple windows, the clipboard, screen readers, system menus and the tray, file dialogs, wake-ups from other threads (`Waker`), pseudo-terminals (`Pty`), windowless rendering (`Headless`), stylesheet file watching (`StyleSheetWatcher`), recording input to a file and replaying it (`App::record_input`, `replay`), the inspector overlay (`App::inspector`), and on the Web the IME text area and the ARIA mirror of the accessibility tree. Also the entry point that re-exports the other crates |
| `apps/demo` | Demo screens shared by desktop and the Web (an example of using `noa-gpui-platform`) |
| `apps/desktop` | The desktop executable `noa-demo` |
| `apps/web` | The Web Wasm (two variants, WebGPU and WebGL2) and the loader |

## Using it from your own app

Add only `noa-gpui-platform` as a dependency. On desktop, enable `native`; on the Web, enable exactly one of `webgpu` or `webgl2`.

```toml
[dependencies]
noa-gpui-platform = { version = "0.5.2", features = ["native"] }
```

A screen is a type that implements the `Screen` trait and holds the Widget Tree and the reactions to messages emitted by Widgets. Pass it to `App::new` and call `run` to open a window and run it. Crates such as `noa-gpui-core` are re-exported, as in `noa_gpui_platform::noa_gpui_core`. The minimal example is in `crates/ui-platform/examples/hello.rs`.

```sh
cargo run -p noa-gpui-platform --example hello --features native
cargo run -p noa-gpui-platform --example snapshot --features native -- snapshot.png   # Render to PNG without opening a window
```

On the Web, initialize the GPU from a canvas and then use `App::with_gpu` (`apps/web/src/lib.rs`).

## Running

Requires Rust 1.90 or later (a requirement of the tray-icon 0.25 and muda 0.20 dependencies used on macOS and Windows).

### Desktop

```sh
cargo run -p desktop --release                                    # Widget Tree demo (a 1,000-row list)
cargo run -p desktop --release -- --count=10000                   # 10,000 rows
cargo run -p desktop --release -- --count=10000 --bench=600       # Measure 600 consecutive frames of scrolling and row updates
cargo run -p desktop --release -- --scene=catalog                 # UI catalog: built-in Widgets and their variations
cargo run -p desktop --release -- --scene=minios                  # Mini OS: a desktop inside a window, with small apps
cargo run -p desktop --release -- --scene=showcase                # Phase 1: showcase of rendering primitives
cargo run -p desktop --release -- --scene=stress --count=1500     # Phase 1: 1,500 Widgets built directly as a Display List
cargo run -p desktop --release -- --scene=catalog --snapshot=catalog.png   # Write the first frame to PNG and exit (no window or GPU needed)
cargo run -p desktop --release -- --scene=catalog --snapshot=catalog.pdf   # The same frame as a vector PDF
cargo run -p desktop --release -- --scene=catalog --record=session.rec              # Write the window's input to session.rec while it runs
cargo run -p desktop --release -- --scene=catalog --replay=session.rec --snapshot=after.png   # Play it back without a window and write the result
cargo run -p desktop --release -- --scene=catalog --stylesheet=apps/demo/styles/example.noa.css   # Apply a Noa Style sheet and reapply it on every save
cargo run -p desktop --release -- --scene=minios --view-state=demo-state.txt   # Save column widths, dividers, window positions, and so on at exit, and restore them at the next launch
cargo run -p desktop --release -- --scene=catalog --serve=/tmp/noa.sock   # macOS, Linux: run without a window, for a viewer on that socket
cargo run -p desktop --release -- --view=/tmp/noa.sock            # The window that shows it, here or (through `ssh -L`) on another machine
```

In the demo you can click buttons, move focus with Tab / Shift+Tab, activate with Enter / Space, type into text fields (Japanese input through the IME also works, on desktop and the Web), and scroll with the wheel. Frames with no changes are not rendered (0 FPS when idle).

An app can be shown and operated on another machine (macOS and Linux): `App::serve` runs it without a window on a unix socket, and a window with a `RemoteScreen` on the other machine draws its pixels and sends it the input, with the clipboard, files and input method of the machine you sit at. The library does not authenticate; carry the socket through something that does, such as `ssh -L local.sock:remote.sock host`. Assistive technology on the viewer sees only a picture. See [the architecture](docs/architecture.md#appendix-an-app-shown-on-another-machine).

The UI catalog (`--scene=catalog`) has the following 12 groups.

- **LAYOUT:** Layout containers (Container / Stack view / Grid view / Box & separator / Split view / Tab view / Disclosure group / Resizable box / ScrollView / Visual effect view)
- **TEXT:** Text display and input (Label / TextField / Secure field / Search field / Token field / Combo box / Text view / Rich text / Log view / Terminal / Web view)
- **CONTROLS:** Buttons (Button / Checkbox / Radio group / Switch / Disclosure / Pop-up button / Pull-down & combo / Segmented control / Control size)
- **VALUES:** Value input (Slider / Stepper / Color well / Date picker / Path control)
- **INPUTS:** Additional input components (Number input / Shortcut recorder / Form field / Inline editing / Find bar / Ranges / Field affixes / Completions / Furigana)
- **STATUS:** Progress and status display (Progress bar / Spinner / Level indicator / Image view / Vector icon)
- **NOTICES:** Notifications and status display (Toast / Notification banner / Badge and tag / Keycaps / Skeleton / Hover card / Empty state and status bar)
- **DATA:** Data display (Table view / Data grid / Charts / Inspector / Following the end / Outline view / Sidebar / Collection view / Browser / Rule editor / Grouping / Remote rows)
- **MENUS:** Menus and toolbars (Context menu / Menu bar / Toolbar / Menu bar extra)
- **NAVIGATION:** Navigation and commands (Command palette / Breadcrumbs / Anchor navigation / Navigation rail)
- **PRESENTATION:** Things shown above windows (Alert / Sheet / Drawer / Popover / Tooltip / Panel / Standard panels / Inner windows)
- **FOUNDATION:** Component foundations (themes, disabled state, overlays, shadows, animation, keyboard, text editing, drag and drop, multiple windows)

Path-based OS file panels (`FileDialogRequest`: `NSOpenPanel` / `NSSavePanel` on macOS, Common Item Dialog on Windows, XDG Portal on Linux) are desktop-only; for cross-platform open/save on both desktop and Web (used by the data grid's CSV import/export and PDF export), use `FileTransfer` / `FileTransferResult` (`Screen::take_file_transfers` / `file_transfer_finished`).

The catalog app's menus (File / View / Go / Help) appear in the OS menu bar on macOS desktop, and at the top of the window on Windows, Linux, and the Web. The desktop version also shows a menu bar extra (a system tray icon on Windows, a StatusNotifierItem icon on Linux; it does not appear on desktops without a supporting panel).

Each group is laid out section by section. The navigation on the left moves to each section, and scrolling the page keeps the navigation's selection in sync. The navigation items and the reorderable rows are custom Widgets defined in `apps/demo/src/catalog/`, and double as an example of implementing Widgets outside `noa-gpui-core`.

The mini OS (`--scene=minios`, `?scene=minios` on the Web) is a desktop inside a single window. It has a menu bar, windows inside the window, a dock for minimized windows, and an app launcher, with four apps built only from framework parts: Finder (a sidebar and file list, search within a folder, opening applications, plain text and pictures), Notes (creating, editing, deleting, and full-text searching notes; the first line is the title), Calculator, and Settings (style, appearance, accent color, contrast, motion) (`apps/demo/src/mini_os/`).

There is also a notification center that opens from the right edge of the desktop (incoming notifications appear as a Toast in the top right, and the unread count appears as a badge on the launcher; in the panel they can be dismissed one at a time or all at once), and an App Switcher that lists the open windows and switches between them ([#24](https://github.com/simota/noa-gpui/issues/24)). The App Switcher opens with ⌥Tab (Ctrl+Tab / Alt+Tab on Windows and Linux); while holding the key, choose with Tab / Shift+Tab, and release to switch. On macOS the OS takes ⌘Tab first, so ⌥Tab is used instead.

To check the display on Linux (X11) from macOS or elsewhere, you can use the Ubuntu desktop environment in Docker ([tools/linux-desktop](tools/linux-desktop/README.md)).

### Web

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
./apps/web/build.sh                                  # Output the WebGPU and WebGL2 versions to apps/web/dist
python3 -m http.server 8765 --directory apps/web/dist
```

Open `http://127.0.0.1:8765/`: if a WebGPU adapter can be obtained, the WebGPU version starts; otherwise, the WebGL2 version starts. If the WebGPU version fails to initialize, it also switches to the WebGL2 version on a new canvas. `?backend=webgl2` selects the version, and `scene` / `count` / `bench` can be given in the URL in the same form as on desktop (measurement results go to the console).

The Web has no system fonts, so the bundled Inter covers Latin text only. The loader fetches `fonts/NotoSansJP-Regular.otf` (Noto Sans JP, SIL Open Font License 1.1, `apps/web/fonts/`) while the build downloads and hands it to `App::with_font`, so Japanese text renders; if the fetch fails, the demo starts without it.

### Tests

```sh
./scripts/verify.sh          # fmt, clippy, tests, GPU tests
./scripts/verify.sh --full   # The above, plus the wasm clippy, benchmarks and commit subjects (same as CI)
cargo test --workspace --exclude web --features demo/native,noa-gpui-render-wgpu/native   # Tests only
```

```sh
./apps/web/tests/run.sh      # Build both Web variants and run every Web e2e test on both, in headless Chromium (needs Playwright; no GPU)
```

The Web e2e tests drive the real Web build as a user would (keys, the clipboard, the file chooser, downloads, reloads, going from one demo to another with Back and Forward, a look carried between them, a benchmark run, an address the demo refuses), and `render.e2e.mjs` checks that the WebGPU build draws the same pixels as the WebGL2 build. They are run by hand; they are not part of `scripts/verify.sh` or CI.

The `noa-gpui-render-wgpu` tests actually render offscreen on the GPU and read the pixels back to verify them (a GPU adapter is required; without one, `verify.sh` runs them on SwiftShader when Playwright's Chromium is installed, as `gpu-swiftshader`). The full output of a failed check goes to `.verify/<check-name>.log`. The command that runs only one feature's tests is in [docs/feature-map.md](docs/feature-map.md).

### Benchmarks (no GPU needed)

```sh
cargo bench -p noa-gpui-core --bench ui_tree                     # 10,000 rows (40,002 Widgets)
BENCH_ROWS=50000 cargo bench -p noa-gpui-core --bench ui_tree
```

Prints the p50 / p95 / p99 of `UiTree::prepare` (layout, repaint, Display List assembly) for scroll-only frames and for frames that change one row's text while scrolling.

```sh
cargo bench -p noa-gpui-core --bench table                       # A 100,000-row table
BENCH_ROWS=1000000 cargo bench -p noa-gpui-core --bench table
```

Prints the time of one frame, from input handling to `UiTree::prepare`, for scrolling, click selection, range selection, keyboard selection, and select-all in the table view. Fails if any frame exceeds 16ms.

```sh
cargo bench -p noa-gpui-core --bench desktop                     # 20 windows × 500 Widgets
BENCH_WINDOWS=50 BENCH_WIDGETS=1000 cargo bench -p noa-gpui-core --bench desktop
```

Prints the time of one frame for dragging a title bar, resizing from a corner, and bringing a window to the front, for windows inside a window. Fails if any frame exceeds 16ms.

```sh
cargo bench -p noa-gpui-core --bench styling                     # A stylesheet on 2,000 rows (8,101 Widgets)
BENCH_ROWS=10000 cargo bench -p noa-gpui-core --bench styling
```

For a stylesheet (type, class, ID, state, descendant and child selectors, `:nth-child`, `:not()`, `!important`), prints the time of `UiTree::set_stylesheet`, which re-resolves every Widget, and the time of one frame when the pointer moves to a different row every frame.

```sh
cargo bench -p noa-gpui-core --bench text_view                   # Editing a 10,000-line text
BENCH_LINES=100000 cargo bench -p noa-gpui-core --bench text_view
```

Prints the time of one frame per keystroke in a text view, from input handling to `UiTree::prepare`: typing at the start, middle and end, Backspace, Enter, pasting lines, IME composition and undo. Fails if any frame exceeds 16ms.

```sh
cargo bench -p noa-gpui-render-wgpu --features native --bench gpu_frame   # CPU / GPU time of a full repaint (GPU required)
```

## Documentation

- [Feature map — where each feature's code, tests, and benchmarks live](docs/feature-map.md)
- [Architecture — current design, invariants, and cross-platform bridges](docs/architecture.md)
- [Noa Style — CSS-like styling](docs/styling.md)
- [Implementation decisions archive (#1–#16)](docs/decisions-archive.md)
- [Plans & records: inner windows](docs/plans/inner-windows.md) · [Web clipboard](docs/plans/web-clipboard.md) · [WebGPU parity](docs/plans/webgpu-parity.md)
- [AGENTS.md — what agents ask a person before doing](AGENTS.md)

## Roadmap

| Phase | Scope | Status | Issue |
| --- | --- | --- | --- |
| 1 | GPU Renderer MVP | Done | [#1](https://github.com/simota/noa-gpui/issues/1) |
| 2 | UI Core / Layout | Done | [#2](https://github.com/simota/noa-gpui/issues/2) |
| 3 | Mobile support | Canceled (iOS and Android were dropped from the targets) | [#3](https://github.com/simota/noa-gpui/issues/3) |
| 4 | Optimization | Done | [#4](https://github.com/simota/noa-gpui/issues/4) |
| — | Windows inside a window | Done | [#16](https://github.com/simota/noa-gpui/issues/16) |
| — | macOS standard UI components | Done | [#15](https://github.com/simota/noa-gpui/issues/15) ([#6](https://github.com/simota/noa-gpui/issues/6)–[#14](https://github.com/simota/noa-gpui/issues/14)) |

Desktop (Windows / macOS / Linux) comes first, followed by the Web.

## License

[MIT](LICENSE)
