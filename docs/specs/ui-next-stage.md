# UI next stage: implementation spec

Baseline: commit `74fe0ba`. All `file:line` references are to that commit.
A path without a folder is in the unit's own folder: `apps/demo/src/` for the demo, `apps/demo/src/catalog/` in units D and F, `crates/ui-core/src/widgets/` in unit A.
Pictures and replays named "baseline" are the factory's `shots/base` and `replay` directories, which are outside this repository.

- [Findings that shape the design](#findings-that-shape-the-design)
- [Units and order](#units-and-order)
- [Unit A: accent and muted text, palette, section list](#unit-a-accent-and-muted-text-palette-section-list)
- [Unit B: shared header and Benchmark](#unit-b-shared-header-and-benchmark)
- [Unit C: one look in every demo](#unit-c-one-look-in-every-demo)
- [Unit D: catalog shell, overview and cards](#unit-d-catalog-shell-overview-and-cards)
- [Unit E: Mini OS](#unit-e-mini-os)
- [Unit F: captions and the Theme section](#unit-f-captions-and-the-theme-section)
- [Unit G: browser tests and index](#unit-g-browser-tests-and-index)
- [Checked by the orchestrator in a window](#checked-by-the-orchestrator-in-a-window)
- [Walls and what removes them](#walls-and-what-removes-them)
- [Flows and states](#flows-and-states)
- [Open questions and the defaults taken](#open-questions-and-the-defaults-taken)

## Findings that shape the design

**The renderer blends in linear light, the theme's tests blend in sRGB.** `over` mixes sRGB values (`crates/ui-core/src/theme.rs:573`). The renderer blends linearly into an sRGB target, on the desktop and in both Web builds (`crates/ui-render-wgpu/src/gpu.rs:98`, `crates/ui-render-wgpu/src/software.rs:4`); a surface with no sRGB form blends in sRGB (`crates/ui-render-wgpu/src/gpu.rs:123`). Linear blending reproduces the pixels measured on the pictures:

| Text at the baseline | Ground on screen | Ink | Contrast |
|---|---|---|---|
| Selected section, Big Sur light | `#eff1fe` | `#3b6cf6` | 4.01 |
| Selected section, Big Sur dark | `#2a386e` | `#3b6cf6` | 2.47 |
| Selected section, Liquid Glass dark | `#575e81` | `#3b6cf6` | 1.40 |
| Header search placeholder | `#5a5b60` | `#b8c0d8` | 3.73 |

An accent ink chosen on sRGB grounds alone falls below 4.5:1 on screen for 63 of 140 combinations (seven designs, two appearances, ten accents). The ink is therefore checked in both blend spaces.

Muted text fails for the same reason where dark surfaces are translucent: in Liquid Glass dark it measures 2.78 on a card, in Noa dark 3.70 on a card, and 2.66 is computed on Noa's alternate surface. In the other twelve themes it reaches at least 4.51 on every ground in both blend spaces.

**Existing tests fix parts of the look.** No test may be deleted or weakened, so the design works with these:

| Test | What it fixes |
|---|---|
| `crates/ui-core/tests/navigation.rs:1295` | `AnchorNav` cuts a long title with an ellipsis by default: wrapping is opt-in |
| `crates/ui-core/tests/navigation.rs:405` | `kbd` finds the keyword `keybinding` by scattered letters: only longer keywords refuse them |
| `crates/ui-core/tests/notices.rs:249` | A strong outlined tag has a frame and text of one colour |
| `crates/ui-core/src/theme.rs:689` | Muted text reaches 4.5:1 on the three grounds blended in sRGB: a floor, not a value |
| `crates/ui-core/tests/controls.rs:677`, `:870`, `:883`; `crates/ui-core/tests/data.rs:4334` | Text drawn muted equals `theme.muted`, whatever it is. No test names a muted colour, so its value can change |
| `apps/demo/src/mini_os/mod.rs:3506` | The empty shelf keeps its label text: the shelf is left unpainted, the label stays |
| `apps/demo/src/mini_os/mod.rs:2945` | At 1100×720 the Finder's Date Modified column starts hidden |
| `apps/demo/src/mini_os/mod.rs:3589` | A zoomed Finder at 1100×720 gains more than 200 pt of table height |
| `apps/demo/src/mini_os/mod.rs:3771` | The bell and the launcher buttons start at the same height |
| `apps/demo/src/catalog/mod.rs:4129` | At most 20 pt between an example and its divider: free space goes below the caption |
| `apps/demo/src/catalog/layout.rs:1069` | A caption's code is one `Label` holding the plain code, a direct child of its card |
| `apps/demo/src/catalog/mod.rs:3959` | Go to Top lands at offset 0 |
| `apps/demo/src/app.rs:928` | The controls "Increment", "Search sections and commands" and "Demos" stay reachable by name |

**A throwaway prototype of the risky parts ran against the existing tests.** It covered the palette rules, the header above the Mini OS menu bar, the opening window sizes, dock tiles, a 420 pt tall Settings window, the filled card grid and code captions. All 41 navigation tests passed, and every one of the 93 section titles found itself first. In the demo crate the only failure left was the caption lookup listed above, which the prototype broke by changing that caption's text.

A second prototype held the two muted values, the page width and card spans of unit D, and the first windows of unit E below a header and a dock of the new height. All tests of `noa-gpui-core` and of the demo crate passed. The numbers given for them below are read from its layout and its pictures.

## Units and order

| Unit | Files (no file is in two units) | After |
|---|---|---|
| A | `crates/ui-core/src/theme.rs`; `crates/ui-core/src/widgets/{anchor_nav,command_palette,toast,tone,badge,banner,outline,shortcut_recorder,find,table}.rs`; `crates/ui-core/tests/navigation.rs` | — |
| B | `apps/demo/src/{header,ui_demo,bench,timing}.rs` | — |
| C | `apps/demo/src/app.rs`; `apps/web/src/lib.rs` | — |
| D | `apps/demo/src/catalog/{mod,kit}.rs`; `apps/demo/src/catalog/overview.rs` (new) | A, B |
| E | `apps/demo/src/mini_os/mod.rs`; `apps/demo/src/mini_os/viewer.rs` (new); `crates/ui-core/src/widgets/desktop.rs`; `crates/ui-core/tests/desktop.rs` | B |
| F | `apps/demo/src/catalog/{controls,data,foundation,inputs,layout,menus,navigation,notices,presentation,status,text,values}.rs` | D |
| G | `docs/feature-map.md`; `README.md`; `apps/web/tests/{demos,render}.e2e.mjs`; this file | C, E, F |

A, B and C run together; then D and E; then F; then G. E does not wait for A or C.

Rules for every unit:

- Public API of `crates/` only grows, by functions, builders and new types. No new `Role` variant and no new public field on `Theme`: either breaks a caller's exhaustive match or struct literal.
- No new dependency and no new Cargo feature. No test deleted, ignored or weakened.
- New tests go into existing test files or `#[cfg(test)]` modules, so `every_integration_test_and_bench_is_in_the_feature_map` holds before G updates the map.
- The demo crate's modules are private (`apps/demo/src/lib.rs:3`): an item without a caller in the same unit is a dead-code warning, and clippy runs with warnings denied.
- A widget that captures the pointer handles `Event::CaptureLost` (`crates/ui-core/tests/conventions.rs:172`).
- Snapshots are taken with `target/release/noa-demo --scene=… --size=WxH --replay=FILE --snapshot=OUT.png`, once in light and once with the dark preamble below. Contrast is read from the PNG: the most frequent colour in the text's box against the colour furthest from it.
- `./scripts/verify.sh` passes at the end of each unit, with Python 3.11 or later first in `PATH`.

Dark preamble for catalog replays; the unit's own steps follow from 2.0:

```text
0.5 key Char('k') cmd
0.6 text "Appearance: Dark"
0.8 key Enter -
```

Benchmark and Mini OS snapshots in dark start from the catalog with this preamble and then switch demo in the header, because the command line has no appearance option.

## Unit A: accent and muted text, palette, section list

### Accent as text

Text is written in the raw accent at `widgets/anchor_nav.rs:406`, `widgets/toast.rs:271`, `widgets/shortcut_recorder.rs:184`, `widgets/find.rs:720`, `widgets/badge.rs:367` and `widgets/table.rs:4668` (in `crates/ui-core/src/`). `Tone::ink` (`tone.rs:62`) checks the background and the surface, but not the wash that tags, badges and banners put under their text.

1. In `theme.rs` add:

   ```rust
   pub struct AccentWash { pub fill: Color, pub ink: Color }
   impl Theme {
       pub fn accent_text(&self) -> Color;
       pub fn accent_wash(&self, strength: f32) -> AccentWash;
   }
   ```

   `accent_wash(strength)` returns the accent at `strength` opacity and the ink to write on it. The grounds are the background, the surface over it and the alternate surface over it, each under the fill, each composited in linear light and in sRGB: six grounds. The ink is the accent pulled toward `self.text` in 5% steps until it reaches `TEXT_CONTRAST` on all six. When the text colour itself does not reach it, the strength drops by 0.02 and the search repeats. At strength 0 an ink exists for every design, appearance and accent in the test table. `accent_text()` is `accent_wash(0.0).ink`.
2. Compute each ground's luminance once, then compare each candidate ink with those numbers: `Tone::ink` runs per table cell (`widgets/table.rs:4634`).
3. Expected results at strength 0.14:

   | Theme | Ink | Lowest contrast |
   |---|---|---|
   | Big Sur light, own accent | `#345ac4` | 4.62 |
   | Big Sur dark, own accent | `#92abf3` | 4.52 |
   | Liquid Glass dark, own accent | `#cfdaf8` | 4.53 |
   | Noa light, own accent | `#6d532c` | 5.01 |

4. `anchor_nav.rs`: the active row uses `accent_wash(0.14)` for its fill and title. The 3 pt bar stays in the accent.
5. `toast.rs`: the action uses `accent_wash(0.0).ink`; its hover and press washes stay.
6. `shortcut_recorder.rs`: while recording, fill and prompt come from `accent_wash(0.12)`.
7. `find.rs`: a toggle that is on uses `accent_wash(0.2)` for fill and label, and the accent for its border.
8. `tone.rs`: keep `ink(cx)` for plain grounds and add `ink_on_wash(cx, strength)`, both on the same six-ground search, for every tone. Pass the strength the fill was drawn with after the dark reduction in `wash` (`tone.rs:53`). Success and critical text on a pill's wash computes to as little as 2.31 today (critical, Liquid Glass dark).
9. `badge.rs`, `banner.rs`, `outline.rs`, `table.rs`: text on a wash uses `ink_on_wash`. The strong outlined look uses that ink for frame and text.

Marks, borders, icons, focus rings and carets keep the raw accent: their minimum is 3:1, not 4.5:1.

### Muted text

The value of `muted` changes in the two themes that fail (`theme.rs:258`, `theme.rs:351`). `Role::Muted`, the field and every use of them stay.

| Theme | Now | Then | Lowest now | Lowest then | On a card, then |
|---|---|---|---|---|---|
| Liquid Glass dark | `#a0a6b4` | `#d2d5dd` | 2.78, on the surface | 4.62 | 4.62 |
| Noa dark | `#aaa69d` | `#dcdbd4` | 2.66, on the alternate surface | 4.62 | 6.48 |

Each new value is today's, pulled toward the theme's text in the 5% steps of `readable` until the background, the surface and the alternate surface all reach `TEXT_CONTRAST`, blended in linear light and in sRGB. They are written as constants, like the values they replace. The other twelve themes keep theirs; the lowest is Flat + Vibrancy light, 4.51 on the background.

Muted then stands only 1.35:1 (Liquid Glass dark) and 1.29:1 (Noa dark) from the text colour, so size and weight carry the order there: a caption is 12 beside 14, a group name 600.

### Palette ranking

"Disclosure" and "Disclosure group" get the same score, because both hold the query at their start, and the list order decides (`command_palette.rs:421`, `command_palette.rs:775`). "theme" matches `PathItemClicked` in three runs (`command_palette.rs:437`).

1. A title that equals the query, ignoring case and spaces, gets `TITLE_EXACT = 4` on top of the title bonus.
2. A keyword matched in more than one run is refused when it is longer than `LONGEST_KEYWORD_ABBREVIATED = 12` characters. Titles still match scattered letters.

### Section list

Two opt-in builders on `AnchorNav`; without them nothing changes.

1. `wrap_titles(bool)`: a title wider than its row wraps to at most two lines at word boundaries, and ends in an ellipsis after the second. The wrap width is `MeasureInput::wrap_width()` less twice `PAD_X`. The row is as tall as the taller of the regular (500) and the active (700) weight needs, so moving the highlight never shifts the rows. A title shown whole has no tooltip.
2. `idle_above_first(bool)`: nothing is highlighted while the first section is below the reading line. `sync` then yields `None` where it yields the first anchor today (`anchor_nav.rs:170`), and the highlight starts as `None`.

### Acceptance

- `theme.rs`: `accent_text_reads_on_every_ground_in_both_blend_spaces`, a table over `Design::ALL`, both appearances, strengths 0, 0.12, 0.14, 0.16 and 0.2, and the accents of `text_on_the_accent_stays_legible_when_hovered_and_pressed` (`theme.rs:784`). Every ink is at least 4.5:1 on all six grounds.
- `theme.rs`: `muted_text_reads_on_every_ground_in_both_blend_spaces`, a table over `Design::ALL` and both appearances: `muted` on the background, the surface and the alternate surface, the last two in linear light and in sRGB, is at least 4.5:1. A failure names theme, ground and blend space. `every_theme_meets_wcag_contrast` (`theme.rs:689`) stays as it is.
- `theme.rs`: `linear_grounds_match_the_renderer`: 0.14 of `#3b6cf6` over white gives `#eff1fe`, within 1 per channel.
- `tone.rs`: `ink_on_a_wash_is_readable_in_every_theme`, over all tones and the strengths 0.12, 0.14 and 0.16.
- `navigation.rs`: `the_exact_title_comes_first`, `a_long_keyword_is_not_found_by_scattered_letters`, `a_long_title_wraps_whole_when_asked`, `moving_the_highlight_keeps_wrapped_rows_in_place`, `nothing_is_highlighted_above_the_first_section_when_asked`.
- `cargo test -p noa-gpui-core` and `cargo bench -p noa-gpui-core --bench table` pass, the bench with every frame within 16 ms.
- Catalog at 1280×800 in Liquid Glass dark and in Noa dark, on the baseline layout (the dark preamble, the palette to Theme, a click at 305,385 or 368,423): the group names in the sidebar and the captions on the cards measure at least 4.5:1.
- Catalog at 1280×800, light and dark: the selected section measures at least 4.5:1. The baseline replay `palette.txt` ("theme") lists Theme and not Path control. Typing `Disclosure` and Return lands on Disclosure.

## Unit B: shared header and Benchmark

Built: taken over by `git cherry-pick 9a10d145..c5b9884`, not implemented again. Units D and E build on the `header.rs` of `c5b9884`.

### Header

The header is assembled by hand in `ui_demo.rs:76` and `catalog/mod.rs:259`, and the Mini OS has none (`mini_os/mod.rs:772`). The chosen demo is a 9% white box with a border (`header.rs:273`), as is the search box (`catalog/kit.rs:795`).

1. In `header.rs` add:

   ```rust
   pub struct Header { pub bar: WidgetId, pub tools: WidgetId, pub status: WidgetId, switcher: Switcher }
   impl Header {
       pub fn insert(tree: &mut UiTree, root: WidgetId, current: DemoScene) -> Self;
       pub fn set_compact(&self, tree: &mut UiTree, compact: bool);
   }
   ```

   The bar's children in order: brand, demo buttons, demo menu, `tools`, spacer, status. The left padding is 16 in every demo, so brand and demo buttons sit at the same place. `tools` is an empty row with an 8 pt gap that the catalog fills. The demo menu stays the next sibling after the demo buttons, which `find_switcher_widgets` relies on (`app.rs:353`).
2. The bar keeps its height of 44 plus a 1 pt divider and its fixed dark fill `#1e2230`.
3. Colours of `SwitchButton`, opaque so that blending cannot muddy them:

   | State | Fill | Text |
   |---|---|---|
   | Chosen demo, and the compact menu button | `#e8ebf4` | `#1e2230`, weight 600 |
   | Other demo | none | `#d5dbea` |
   | Other demo, hovered | `#2f3547` | `#d5dbea` |
   | Other demo, pressed | `#3a4157` | `#ffffff` |

   No border on any of them. The focus ring stays `#9db8ff`, 3 pt outside the button.
4. Names, roles, tooltips and keys of the switcher stay (`header.rs:359`, `header.rs:383`, `header.rs:399`).

### Running a benchmark on the screen

`Meter` measures only with `bench_frames` set, and `finished` closes the app (`bench.rs:29`, `ui_demo.rs:413`).

1. In `bench.rs` add a run that lives beside the launch option:

   ```rust
   pub const RUN_FRAMES: u32 = 300;
   pub struct RunResult { pub fps: f32, pub cpu_p95: f32, pub frames: usize, pub backend: String, pub stopped: bool }
   pub enum Run { Idle, Running { done: u32 }, Finished(RunResult), StoppedEmpty }
   impl Meter {
       pub fn start_run(&mut self);
       pub fn stop_run(&mut self);
       pub fn run(&self) -> &Run;
       pub fn running(&self) -> bool;
   }
   ```

   A run records into its own `FrameTimer`, so the pause before it is not counted as a frame. `presented` advances it and finishes it at `RUN_FRAMES`. `start_run` replaces an earlier result. `stop_run` keeps a result from two frames on; with fewer there is no interval, and the state is `StoppedEmpty`. `start_run` does nothing while `bench()` holds.
2. `bench()`, `finished()`, `print_report` and the status line keep their behaviour: `--bench=N` prints the same report and exits.
3. `timing.rs` changes only if a run needs an accessor that `Summary` lacks.
4. In `ui_demo.rs`, `continuous` is `meter.bench() || meter.running()`, and `before_frame` calls `bench_step` in both cases. `wants_close` stays `meter.finished()`. When a run ends no further frame is asked for.
5. The panel, top to bottom:

   | Part | Content |
   |---|---|
   | Title, 24/700 | `{rows} rows in one widget tree` (unchanged) |
   | Primary button | `Run benchmark`, or `Stop` while running |
   | Hint, 12 muted | `Scrolls the list and changes a row for 300 frames.` |
   | Progress, hidden unless running | `ProgressBar` as wide as the panel, and `120 of 300 frames` |
   | Result, hidden until there is one | heading `Result`, 15/600, then four rows |
   | Text, 14 muted | the present first paragraph |
   | `Rows`, 15/600 | `Change visible values`, `Jump to the middle` |
   | `Widgets in the same tree`, 15/600 | `Increment` with its count, the name field and its greeting |

   Result rows, name in muted 12 and value in 15/600: `Frames per second`, `CPU time per frame, p95`, `Frames`, `Renderer`. A run stopped early shows `120 of 300, stopped` in the third row. Below them, 12 muted: `The display's refresh rate limits frames per second.` The surface presents in FIFO mode (`crates/ui-render-wgpu/src/gpu.rs:203`).
6. `StoppedEmpty` shows `Stopped before a frame was measured. Run it again for a result.` in place of the rows.
7. Keys: the button is `default_button(true)` with `shortcut` ⌘Return (Ctrl+Return elsewhere), which replaces the plain Return that `default_button` sets (`crates/ui-core/src/widgets/button.rs:122`, `button.rs:134`). Return in the name field stays unhandled by the field (`crates/ui-core/src/widgets/editable.rs:824`), so a plain Return would start a run from there. Space or Return on the focused button works it. Escape stops a run. The focus stays on the button when its label changes.
8. The capitals-only headings (`ui_demo.rs:186`) and the paragraph about `--bench` (`ui_demo.rs:149`) go. The launch option stays documented in the README.
9. `Header::set_compact` follows `stacked()` (below 600 pt). In a stacked window the button shows without scrolling at 320×640.

### Acceptance

- `ui_demo.rs`: `a_run_shows_its_progress_then_its_result_and_the_window_rests`: click the button, send 300 `FrameReport`s with 1 ms of CPU time and backend `Metal`; check `done`, the four values, `continuous() == false` and `wants_close() == false`.
- `ui_demo.rs`: `a_run_can_be_stopped_and_run_again`, `stopping_before_a_frame_says_so`, `return_in_the_name_field_does_not_start_a_run`, `the_run_button_shows_without_scrolling_at_320_points`.
- `bench.rs`: `a_run_on_the_screen_leaves_the_launch_benchmark_alone`.
- `header.rs`: `the_chosen_demo_is_a_filled_selection_that_reads`: the four pairs of the table above are at least 4.5:1, and the chosen fill is at least 3:1 against the bar.
- Snapshots of `--scene=ui` at 320×640, 600×800, 1280×800 and 1920×1080, idle and after `0.5 key Enter cmd`. A headless replay presents no frames, so the second picture shows `Stop` and `0 of 300 frames`; the finished state is checked by the unit test.
- The launch benchmark and a finished run: [in a window](#checked-by-the-orchestrator-in-a-window).

## Unit C: one look in every demo

`show_demo_asked_for` copies only the appearance to the next demo (`app.rs:464`, `app.rs:477`); reduced motion is a setting of the tree (`crates/ui-core/src/tree.rs:1182`). On the Web a switch loads another address (`app.rs:445`), so nothing in memory survives.

1. In `app.rs` add `Look { theme: Theme, reduce_motion: bool }`, read from the old tree and applied to the next one. In order: the system appearance as today; `keep_appearance` when the appearance differs, as today; then `set_theme(look.theme)` and `set_reduce_motion(look.reduce_motion)`; then `next.after_input()`, which makes the catalog's View menu and Theme section show the theme they were given (`catalog/mod.rs:1613`, `catalog/foundation.rs:246`).
2. A demo that still follows the system goes on doing so: `the_system_appearance_reaches_a_demo_shown_later` (`app.rs:1129`) stays as it is.
3. For the Web, `Look` has a text form of space-separated fields: `design=Metro accent=2f9e5b contrast=on motion=reduced appearance=dark`. Design names are written without spaces. A field equal to its default is left out; `appearance` is written only when it differs from the system's; an unknown or malformed field is skipped. The default look is the empty text.
4. `Shell` gets `with_look(Option<&str>)` and `keeping_looks(impl Fn(&str))`, built for tests and wasm as `opening_scene_addresses` is (`app.rs:429`). The callback runs when the look has changed after input, and before another address is opened. `app_with_gpu` takes both as arguments.
5. In `apps/web/src/lib.rs`, read and write `sessionStorage` under `noa-gpui-demo.look` with `#[wasm_bindgen(catch)]` externs beside `open_address`: no new `web-sys` feature. When storage is refused, log a warning and go on with the default look.
6. A page restored from the browser's back/forward cache keeps its old look. On `pageshow` with `persisted` set, reload when the stored text differs from the look the page shows.
7. `query_for_scene`, `Config::OPTIONS` and the addresses do not change.

### Acceptance

- `app.rs`: `a_design_accent_contrast_and_motion_chosen_in_one_demo_hold_in_the_others`: set Metro, green, increased contrast, reduced motion and dark in the catalog, then visit Mini OS, Benchmark and the catalog. The whole `Theme` and `reduce_motion` are equal each time.
- `app.rs`: `a_look_survives_its_text_form` over every design, both appearances, two accents and both switches; `a_damaged_look_text_keeps_what_it_can_read`.
- `app.rs`: `where_the_address_names_the_demo_the_look_is_kept_before_leaving`.
- Snapshot at 1280×800 on the baseline layout: the dark preamble, then the palette to Theme, a click on Metro at 470,384 and a click on Mini OS at 366,50. The Mini OS shows square corners and an accent-coloured title bar.
- `cargo clippy -p web -p demo --target wasm32-unknown-unknown` with `--features web/webgpu`, and again with `--features web/webgl2`.

## Unit D: catalog shell, overview and cards

### Shell

1. `Header::insert(…, DemoScene::Catalog)` comes first and gives the root two children, the bar and its divider; then the menu bar, then the body. Today the menu bar is above the header (`catalog/mod.rs:257`).
2. `tools` holds the sidebar button, then the search box. Both keep their names and hints. `Header::set_compact` is on below `NARROW` (880): it shows the demo menu for the buttons and narrows the bar's gap from 12 to 8. It leaves the status alone, so the catalog goes on hiding `Header::status` below `COMPACT` (560).
3. In `kit.rs`, the search box reads as an input: fill `#12151f`, a 1 pt border `#7b86a6`, placeholder and keycap text `#b8c0d8`. The placeholder is then 10.04:1 and the border 4.37:1 against the bar. Hovered, the border is `#b8c0d8`. A toggled icon button is `#3a4157`, a hovered one `#2f3547`: `kit.rs` names both itself, because `header.rs` keeps its fills private and stays as B leaves it.
4. The sidebar's `AnchorNav`, and the drawer's (`catalog/mod.rs:894`), use `wrap_titles(true)` and `idle_above_first(true)`.
5. Above each `AnchorNav` stands a `NavItem` named `Overview`. `NavItem` gains `link()` (focusable, Space and Return, focus ring) and `set_selected`, drawn with `accent_wash(0.14)` and the 3 pt bar as an active anchor is. It is selected while the nav's `active()` is `None`. The menu specimen in `foundation.rs:495` keeps the plain form.
6. Going to the overview (`NavItem`, Go › Go to Top, ⌘↑) sets the page's offset to 0, sets the nav's highlight to `None`, clears the focus and calls `continue_tab_from` with the overview. In the drawer it also closes the drawer.

The overview is not an anchor: anchor indexes are section indexes throughout (`catalog/mod.rs:569`, `catalog/mod.rs:3998`).

### Page width

Everything on the page stands in one column, `content = min(room, PAGE_WIDTH)` wide, with `room` as in `room_for_guides` (`catalog/mod.rs:771`) and `PAGE_WIDTH = 1040`.

1. The column is centred by the padding of the scroll view: left is the present pad plus `floor((room − content) / 2)`, right the present pad plus the rest of `room − content`. What the two add to the pads is exactly `room − content`, and an odd point goes to the right: at 1305 pt, 32 and 33. Both are set where `apply_width` sets the padding (`catalog/mod.rs:812`), and again when the room changes. The scroll view itself stays as wide as the window allows, so the wheel works beside the column and the scroller stays at the window's edge.
2. With the sidebar, the page grows up to a window of 1304 pt and keeps its width from there on. At 1280 pt it is 1016 wide, with the margins of today; at 1920 pt it is 1040 wide with 340 pt free on either side.
3. Left edge: the title, the lead, the guide, the first card of each line and all parts of the overview start at the column's left edge.
4. Right edge: a full line of cards, the guide's grid and the overview's two grids end at the column's right edge. The guide uses the columns of the cards (`GUIDE_COLUMN` becomes `CARD_WIDTH`, `GUIDE_COLUMN_GAP` becomes `CARD_GAP`), so its entries start where cards start. In a section whose cards each take half the page (see [Cards](#cards)), the guide has the same two columns, `repeat(2, minmax(0, 1fr))`, set by `fit_cards` with the cards. When compact it is one `minmax(0, 1fr)` column, because 300 does not fit a page of 288. `folds_in` gets `content`, not `room`, and the number of columns the guide has.
5. Prose is the exception on the right: `LEAD_WIDTH` goes from 720 to 500, which measures 74 characters a line instead of 106. The overview's lead uses the same constant.
6. Tests lay the page out at 1280 pt with the tree alone, without `Catalog::prepare` (`catalog/mod.rs:1706`, `catalog/mod.rs:2549`): the styles given when a section is built must already suit that width, so the guide's grid starts with its `AutoFill` columns.

### Overview

`catalog/overview.rs` builds the first child of the page and returns the widgets to listen to. `Catalog::handle` maps them to `scroll_to` and `open_palette`.

| Part | Content |
|---|---|
| Title, 24/700 | `UI Catalog` |
| Lead, 14, at most `LEAD_WIDTH` wide | `{sections} sections show every widget of noa-gpui, live. Operate a widget in its card, then copy the code under it.` |
| Primary button | `Search sections`, `default_button(true)` with the shortcut ⌘K |
| Heading, 16/600 | `Made for dense data` |
| Four cards | see below |
| Heading, 16/600 | `All sections` |
| Twelve links | the group's name in 14/600, `10 sections` in 12 muted |

| Card, 15/600 | Text, 12 muted |
|---|---|
| `Table view` | `100,000 rows. Sort, filter by value, group and select.` |
| `Data grid` | `Edit cells, freeze columns, find and replace, export CSV.` |
| `Charts` | `Lines, bars and stacked series that follow their data.` |
| `Remote rows` | `A million rows, loaded a page at a time as they scroll in.` |

- Cards and links are `Pressable`s named `Go to Table view`, `Go to Layout, 10 sections` and so on. A group link goes to the group's first section.
- Card padding 16, 8 between title and text, 16 between cards, 40 to the first section. Cards use a grid of `minmax(220, 1fr)` columns, links one of `minmax(150, 1fr)`: from a window of 1244 pt on, four cards fill one line and twelve links fill two. At 320 pt both are one column.
- The counts come from `GROUPS`, never from a literal.

### Cards

1. `fit_cards(window_width)` replaces the card loop in `apply_width` (`catalog/mod.rs:815`) and runs when the page's room changes, as `fold_guides` does (`catalog/mod.rs:784`):
   - columns = `floor((content + 16) / 316)`, at least 1, and 1 when compact. `PAGE_WIDTH` makes three the most;
   - column width = `(content − 16 × (columns − 1)) / columns`;
   - a card spans columns by its nominal width, at most all of them:

     | Nominal width | Columns | At 1280 pt | From 1304 pt on | Such as |
     |---|---|---|---|---|
     | up to 360 | 1 | 328 | 336 | most cards; the Tasks, Pantry and Services tables |
     | up to 600 | 2 | 672 | 688 | Grouping, Remote rows, Outline view |
     | wider | 3 | 1016 | 1040 | Files, Containers, Data grid, Browser, Terminal |

   - with three columns, a section of two or more cards that all span two (Tab view, Empty state and status bar, Charts) gives each half the page, 512 at the full width: two charts stand side by side where each left a third of the line empty. The guides of Tab view and Charts take the same halves; Empty state and status bar has no guide.

   No table is therefore wider than 1040, against a nominal 640 to 760, and a small one stays small. Columns left over at the end of a line stay empty: no card is stretched over them.
2. The grid in `kit::section` stretches its cards (`AlignItems::STRETCH`): cards of one line end at the same height. Free space falls below the caption.
3. `card_sized` reads the caption: text between backticks is code, the rest is prose. The separator ` · ` between two pieces is dropped. A caption without backticks is prose and looks as it does today, so D is complete before F.
4. A card's children, in order: example, divider, one `Label` with every code piece on its own line (`monospace`, 12, `Role::Text`, wrapping), one prose `Label` (12, muted, wrapping), one `CopyButton`. Absent parts are not inserted.
5. Code never breaks inside a token. Before it is given to the label:
   - a word joiner (U+2060) goes on either side of `…`, `-`, `–`, `/` and `"` unless a space is there;
   - a zero-width space (U+200B) goes between `)` and `.`;
   - in a run of more than 36 characters without a space, a zero-width space also goes after `(`.

   `Container::wrapping_row(column_gap, row_gap)` stays as written, which `catalog/layout.rs:1069` needs. The accessible label is the plain code.
6. `CopyButton` in `kit.rs`: 24 pt tall, two-sheets icon and `Copy`, 12/500, no border, `Role::SurfaceAlt` on hover. It writes the plain code, lines joined by a line break, with `EventCx::clipboard` (`crates/ui-core/src/widget.rs:675`), then shows a checkmark and `Copied` for 1.5 s by `request_timer`. Accessible name `Copy {first line of code}`, then `Copied`. Pointer, Space, Return and assistive technology work it.

### Acceptance

- `catalog/mod.rs`: `the_catalog_opens_on_an_overview_that_counts_what_is_in_it`, `the_overview_leads_to_the_data_sections_and_every_group`, `the_sidebar_marks_the_overview_until_the_first_section_is_read`, `cards_fill_the_page_from_600_to_1920_points` (the right margin of the first line equals the left within 1 pt at 600, 720, 900, 1280, 1600 and 1920), `at_1920_points_the_page_keeps_its_width_and_its_edges` (over every section: title, lead, guide and first card share their left edge; the guide and the first line of Table view, Data grid and Charts share their right edge with the overview's cards; no card is wider than 1040), `at_1305_points_the_odd_point_goes_to_the_right` (paddings of 32 and 33 around a column of 1040), `guide_entries_start_where_cards_start` (every section with a guide, at 1280, 1305 and 1920: each card's left edge is the left edge of a guide column; in Tab view and Charts the second entry starts where the second card does), `a_small_table_keeps_to_one_column` (Pantry and Services at 1280 and 1920), `cards_of_a_line_end_together`, `the_search_box_and_the_chosen_demo_do_not_look_alike` (both fills read from `UiTree::display_list`, since `header.rs` keeps the chosen one private).
- `kit.rs`: `a_caption_splits_into_code_and_prose`, `code_breaks_only_between_calls_and_arguments`, `copying_writes_the_plain_code_and_says_so` (clipboard text, the name `Copied`, the name back after 1.5 s).
- All tests of `catalog/mod.rs` pass unchanged. `cargo test -p demo --features native the_keyboard_reaches_every_control_and_sees_it` covers the new controls at 1280 and 640 pt.
- Snapshots at 320×640, 600×800, 900×800, 1280×800 and 1920×1080, light and dark: the overview, Container, Form field, Table view, Data grid and Charts. Search placeholder at least 4.5:1. No nav title ends in an ellipsis at 1280×800.
- CPU time per frame before and after: [in a window](#checked-by-the-orchestrator-in-a-window).

## Unit E: Mini OS

### Shell, dock and shelf

1. `Header::insert(…, DemoScene::MiniOs)` comes before the menu bar. `DemoChosen` sets `demo_switch`. `Header` neither fills nor hides `tools` and `status`. As in the Benchmark, `tools` stays empty and is hidden, `status` shows the meter's status line, and below 600 pt `set_compact` is on and `status` is hidden. The Demos menu stays.
2. Escape with the focus in the header returns to the front window, as from the menu bar and the dock (`mini_os/mod.rs:1661`). While the compact header's demo menu is open, Escape closes that menu and the focus stays on its button. F6 keeps its three stops; the header is reached with Shift+Tab from the menu bar.
3. Each launcher button becomes a `Pressable`: a 32×32 tile, radius 8, in the app's colour from `app_color` (`mini_os/mod.rs:1406`) with a white 18 pt glyph, and the app's name in 11 below it. The bell is the same tile on `Role::SurfaceAlt` with its icon in `Role::Text`. The running dot, the accessible labels, tooltips and `ButtonClicked` stay. The glyphs are `VectorIcon`s written as SVG text in `mini_os/mod.rs`, as `catalog/icons.rs` does.
4. In `desktop.rs` add `Desktop::set_empty_dock_hidden(&mut self, cx, bool)`, false by default. When set and no window is minimized, the strip and its label are not painted and `claims_pointer` leaves the strip to the desktop. The 30 pt stay reserved, so no window moves when the first one is minimized. The Mini OS turns it on; `set_dock_label` goes on as today.

### First windows

In `place_initial_windows` (`mini_os/mod.rs:2014`), for windows still at the frame they were built with:

- desktop at least 1040 wide: content = width − 36; Finder = 51% of it, clamped to 520–880; Notes = the rest, clamped to 470–760; both 62% of the usable height, clamped to 300–640;
- the two stand 12 apart as one group, centred across. Of the height left over, two fifths go above the group and three fifths below it, at least 12 above: the welcome toast stands below;
- a window whose saved frame differs from the built one keeps frame and columns. When one does, or the notification panel is open, the other goes through `WindowManager::place_window` as today, at its new size;
- narrower than 1040: the sizes of today, placed as today where they overlap least;
- a Finder at least 624 wide shows Date Modified, with `set_column_visible`: 150 of sidebar, 12 of padding, 460 of columns and 2 of border. The Name column gets `flex(1.0)`, so no empty strip stands right of the last column.

| Window | Finder | Notes | Height | Left and right | Above / below |
|---|---|---|---|---|---|
| 1280×800 | 634 | 610 | 388 | 12 | 95 / 143 |
| 1440×900 | 716 | 688 | 450 | 12 | 110 / 166 |
| 1920×1080 | 880 | 760 | 562 | 134 | 138 / 206 |

At 1280×800 every column and the whole Welcome note are visible. At 1920×1080 the windows cover 53% of the usable desktop, 16% at the baseline, with equal margins left and right; the Finder's four columns fill its table, and Notes shows its whole first note. The rest stays the plain background: no wallpaper, no widgets and no third window, which would cover the two that the main task needs.

### Opening files

`TableView` emits `RowActivated` with the data row on a double click and on Return (`crates/ui-core/src/widgets/table.rs:744`); `app_message` ignores it (`mini_os/mod.rs:1730`).

1. Add `enum Opens { App(&'static str), Text(&'static str), Picture(Picture), Nothing }` and `fn opens(name, kind) -> Opens`:

   | File | Opens |
   |---|---|
   | An application | that app, with `open_app` |
   | `Notes`, the folder in Documents | the Notes app, whose notes it stands for |
   | `todo.txt` | Notes, on the note titled `todo.txt` |
   | `Screenshot 1.png`, `Screenshot 2.png`, `photo.jpg` | a Viewer window |
   | Every other kind | the alert below |

2. `todo.txt` reads `todo.txt`, `Try the search in the Finder`, `Open a picture`, `Delete a note and undo it`, one per line. When a note with that title exists it is shown in the front Notes window, its search cleared if it hides the note; otherwise the note is added first. Editing it is editing a note.
3. The Finder's toolbar gets an `Open` button left of the search field. It is disabled while no row is selected, and does what Return does. Below the table, 12 muted: `Double-click a file, or press Return, to open it.` The line is hidden in a Finder window less than 400 pt wide, where the button remains.
4. The alert, held in `self.about` so that the existing guards apply (`mini_os/mod.rs:1644`): message `No app here opens “Resume.pdf”`, text `Mini OS opens applications, folders, plain text and pictures. Try todo.txt or Screenshot 1.png on the Desktop.`, button `OK`. When it closes the focus is back on the table and the row is still selected.

### Viewer

`mini_os/viewer.rs` holds `Picture` (a small `Copy` enum) and `PictureView`, a widget that paints the picture with `PaintCx::gradient`, `rounded_rect`, `triangle` and `arc`: a desktop with two windows for each screenshot, hills under a sun for the photo. It needs no image, so `MiniOs::new` keeps its signature and `app.rs` stays with unit C.

- `App::Viewer { picture }` opens at 420×340, titled with the file's name. The picture fits the window at 16:10 with a 12 pt margin, and below it stand the kind and size of the file that was opened, in 12 muted. They come from the file's entry in `FOLDERS` (`mini_os/mod.rs:37`), which also fills the Finder's row, and are written nowhere else: `PNG image · 1.2 MB` for `Screenshot 1.png`, `PNG image · 840 KB` for `Screenshot 2.png`, `JPEG image · 3.1 MB` for `photo.jpg`.
- Opening the same file again brings its window forward. The role is `Image`, with a label that names the file and what it shows.
- Viewer windows count in the dock's status. The launcher keeps its four apps.

### Settings

Two checkboxes under Style, `Increase contrast` and `Reduce motion`, set `with_increased_contrast` and `set_reduce_motion`; `sync_settings` shows both. The window opens at 360×420, and its content scrolls when smaller.

### Acceptance

- `mini_os/mod.rs`: `an_application_opens_from_the_finder`, `a_text_file_opens_as_a_note_that_can_be_edited`, `opening_a_text_file_twice_shows_the_same_note`, `a_picture_opens_in_a_viewer_once`, `the_viewer_shows_the_kind_and_size_of_the_row_it_was_opened_from` (`Screenshot 1.png`, `Screenshot 2.png` and `photo.jpg`, against the cells of the Finder's row and the three texts above), `a_file_no_app_opens_says_so_and_gives_the_focus_back`, `open_is_disabled_until_a_file_is_selected`, `return_and_the_open_button_do_what_a_double_click_does`, `at_1280x800_the_first_windows_show_every_column_and_the_whole_note`, `at_1920x1080_the_first_windows_cover_half_the_desktop_and_stand_centred` (area at least half of the usable desktop, left margin equal to the right within 1 pt, more room below than above, no overlap with each other or the toast), `a_window_left_elsewhere_keeps_its_frame_and_the_other_avoids_it`, `the_header_leads_to_the_other_demos_and_escape_returns_to_the_window` (also with the demo menu open at 320 pt), `settings_change_contrast_and_motion`.
- `crates/ui-core/tests/desktop.rs`: `an_empty_dock_can_be_left_unpainted_and_comes_back_with_a_window`.
- All tests of `mini_os/` pass unchanged. `cargo bench -p noa-gpui-core --bench desktop` passes.
- Snapshots at 320×640, 600×800, 1280×800 and 1920×1080, light and dark: opening state, Calculator, Viewer, alert.
- Replay at 1280×800 for the alert; a click at 77,321 and then a double click at 210,280 open Calculator the same way:

  ```text
  0.50 move 210 376
  0.60 down primary 210 376
  0.65 up primary 210 376
  0.75 down primary 210 376
  0.80 up primary 210 376
  ```

## Unit F: captions and the Theme section

1. Mark the code in every caption with backticks:

   | Now | Then |
   |---|---|
   | `Disclosure::triangle(label) · Disclosure::button()` | both calls in backticks, ` · ` between them |
   | `.aspect_ratio(16 / 9 …) with only the width set` | the call in backticks, then `Only the width is set.` |
   | `UiTree::set_hidden — the others close the gap` | the path in backticks, then `The others close the gap.` |
   | `Flexbox: grow 1 / 2 / 1`, `Unicode` | no code: unchanged |

   Prose is a short sentence, without the dash. Placeholders such as `…` stay in the code.
2. `foundation.rs`, `ThemeDemo`: `sync` also sets the motion checkbox from `tree.reduce_motion()`, and `after_input` compares it. After a demo switch the appearance control shows Light or Dark, not System: when the tree's appearance differs from what System would show, `follow_system` becomes false.
3. `notices.rs:525`: `@ada` is written in `Role::Text`, 600; it is neither selected nor primary. The specimen that names `Role::Accent` in `text.rs:214` stays, as it shows the role itself.

Acceptance:

- `foundation.rs`: `every_caption_marks_its_code`: build each section with a `Kit`; no prose piece holds `::` or a name followed by `(`, and no code piece holds ` · `.
- `foundation.rs`: `the_theme_section_shows_a_look_set_elsewhere`: set theme and reduced motion on the tree, call `after_input`, and read the controls.
- `the_palette_finds_*` in `catalog/mod.rs` pass unchanged: captions feed the palette's keywords (`catalog/mod.rs:1270`).
- Snapshots of one section per file at 320×640 and 1280×800, light and dark: code in the code font, no token broken, `Copy` under it.

## Unit G: browser tests and index

1. `apps/web/tests/demos.e2e.mjs:28`: the demo buttons are at the same place in every demo, so both positions have y = 22. Read the x of Mini OS from a 1280×800 snapshot.
2. `demos.e2e.mjs`, new test `a look chosen in one demo holds in the others, after Back and after a reload`: choose Metro, green and reduced motion in the catalog; check the Settings controls of the Mini OS, then Back, then a reload. A second new test runs the benchmark from its button, waits for the `Frames per second` row and checks that the page still runs.
3. `apps/web/tests/render.e2e.mjs:152`: the click on Visual effect view gets its new y.
4. `docs/feature-map.md`: add `overview.rs`, `viewer.rs`, `Theme::accent_wash`, the `AnchorNav` builders, the Benchmark run and the carried look, with their tests. `README.md:149`: the Finder opens files, and Settings has contrast and motion.
5. Delete this file: its content is then in the code, the tests and the commits.
6. Run `./scripts/verify.sh --full`, both Web builds with every file in `apps/web/tests/`, and the benches against the baseline.

## Checked by the orchestrator in a window

These need an unlocked display that presents frames, so no unit's own run checks them. Each starts from `cargo build -p desktop --release`.

- B, `target/release/noa-demo --scene=ui --bench=120; echo "exit $?"`: the report has the lines `backend`, `scene`, `target`, `draw items`, `batches`, `frames`, `fps`, `frame interval` and `cpu per frame`, as at the baseline, with 120 frames; then `exit 0`.
- B, `target/release/noa-demo --scene=ui`, then ⌘Return: `Stop` and the progress show while the list scrolls; after 300 frames the four result rows show, `Frames` says 300, the button says `Run benchmark` and the list rests.
- D, `target/release/noa-demo --scene=catalog --bench=300; echo "exit $?"`, on the commit D starts from and on D's last commit: `p95` in the line `cpu per frame` is below 16 ms both times; then `exit 0`.

## Walls and what removes them

| Wall | Unit | Check |
|---|---|---|
| D1 nothing opens in the Finder | E | the opening tests of E; replay to the alert and to Calculator |
| D2 Benchmark cannot run | B | `a_run_shows_its_progress_then_its_result_and_the_window_rests`; G's browser test |
| D3 contrast below 4.5:1 | A for the selected section and other accent text; D for the search box | A's contrast tables; both measured on PNGs, light and dark |
| D3 in muted text, beyond the goal's list: 2.78 in Liquid Glass dark, 2.66 in Noa dark | A, by the value of `muted` in those two themes | `muted_text_reads_on_every_ground_in_both_blend_spaces`; group names and captions measured on PNGs in both |
| D4 palette | A | `the_exact_title_comes_first`, `a_long_keyword_is_not_found_by_scattered_letters`; replays |
| D5 look lost between demos | C; F and E for the controls that show it | C's test over three demos; G's browser test |
| H1 opens on Container | D | `the_catalog_opens_on_an_overview_that_counts_what_is_in_it`; snapshots |
| H2 code as grey prose | D for the parts, F for the captions | `every_caption_marks_its_code`, `copying_writes_the_plain_code_and_says_so` |
| H3 selection looks like an input; no header in Mini OS | B for the look, D and E for its use | `the_search_box_and_the_chosen_demo_do_not_look_alike`; the header at the same pixels in three snapshots |
| H4 first windows, dock, shelf | E | `at_1280x800_the_first_windows_show_every_column_and_the_whole_note`, `at_1920x1080_the_first_windows_cover_half_the_desktop_and_stand_centred`; snapshots |
| H5 ragged cards, blank third, cut titles | D with A's `wrap_titles` | `cards_fill_the_page_from_600_to_1920_points`, `cards_of_a_line_end_together`, `at_1920_points_the_page_keeps_its_width_and_its_edges`; snapshots at 600, 720, 900 and 1920 |

## Flows and states

### F1 Catalog

| State | What shows | In | Out |
|---|---|---|---|
| Normal | overview, or a section with live cards | open; overview card, sidebar, palette, Go menu | any of the same; ⌘↑ to the overview |
| Empty | palette: `No section or command matches. Try a component name, such as Table.` | a query nothing holds | edit the query; Escape |
| Loading | placeholders in Remote rows | scrolling to rows not loaded | the page arrives |
| Copied | checkmark and `Copied` on the card's button | Copy | after 1.5 s |
| Failure | none for copying: `Clipboard::write_text` returns nothing (`crates/ui-core/src/clipboard.rs:6`) | — | — |
| Disabled | New Note Window on the Web | a build without OS windows | — |
| Long text | nav title on two lines; code wrapped between calls | a title or call wider than its room | a wider window |
| Narrow | below 880: demo menu and sections drawer; below 560: one column, no status | resize | resize; Escape closes the drawer |
| Wide | from 1304: the page stays 1040 wide, centred beside the sidebar | resize | resize |

### F2 Benchmark

| State | What shows | In | Out |
|---|---|---|---|
| Normal, idle | `Run benchmark`, its hint, no result | open | run |
| Empty | no result area until a run has ended | open | first run ends |
| Running | `Stop`, progress bar, `n of 300 frames`; the list scrolls | button, ⌘Return | 300 frames; Stop; Escape |
| Result | four rows; `Run benchmark` again | 300 frames, or stopped after two or more | a new run replaces it; leaving the demo drops it |
| Failure | `Stopped before a frame was measured. Run it again for a result.` | stopped before two frames | run again |
| Disabled | demo buttons absent while `--bench=N` runs, as today | launch option | the app exits |
| Long text | a long renderer name wraps in its row | the backend's name | — |
| Narrow | controls above the list; the button in view | below 600 | above 600 |

A hidden window gets no frames: the run waits and goes on when the window shows again. The time in between counts as one long frame interval.

### F3 Mini OS

| State | What shows | In | Out |
|---|---|---|---|
| Normal | Finder on Documents beside Notes | open | sidebar, search, open a file |
| Opened | the app, the note or the Viewer in front | double click, Return, Open | close, minimize, another window |
| Empty | Finder: `No files in … match …`; Notes: `No notes yet…`; no shelf | search without a match; last note deleted; nothing minimized | clear the search; New; minimize |
| Loading | none: everything is in memory | — | — |
| Failure | the alert naming the file and what does open | a file without an app | OK, Return or Escape; the focus returns to the row |
| Deleted | toast `Deleted “…”` with Undo | Delete | Undo restores the note in its place; the toast's time ends |
| Disabled | Open without a selection; Delete without a note | nothing selected | select a row |
| Long text | notes scroll; file names end in an ellipsis | content beyond its room | a larger window |
| Wide | larger first windows, centred as a pair; from about 1760 they stop growing and the margins grow | the size at opening | move, resize or zoom a window |
| Narrow | below 1040: today's window sizes, overlapping when there is no room; below 640: two dock rows; below 600: demo menu | resize | resize |

### F4 Appearance

| State | What shows | In | Out |
|---|---|---|---|
| Normal | the system's appearance, Big Sur, its own accent | open | a choice in the Theme section, the View menu or Settings |
| Chosen | every demo in that look, with the controls showing it | a choice | another choice; System in the catalog |
| Empty | the default look: nothing stored | no choice made | a choice |
| Loading | none: applied in the frame that shows the next demo | — | — |
| Failure | Web storage refused: the look holds until the next address, and a warning is logged | private windows, blocked storage | storage allowed |
| Disabled | none | — | — |
| Long text | design buttons wrap to more lines | a narrow card | a wider one |
| Narrow | Settings scrolls; the Theme cards are one column | below 560 | above 560 |

## Open questions and the defaults taken

| Question | Default taken | Why |
|---|---|---|
| Liquid Glass dark and Noa dark lose contrast where translucent surfaces stack: on a striped table row in a card the text itself measures 2.97 and 4.50, a muted column title 1.33 and 1.99. Change the surfaces? | No; reported for a decision. The new `muted` raises the titles to 2.20 and 3.47 | No value of `muted` can pass where the text colour does not. The cure is another surface value or an opaque table ground, which changes how the two designs look |
| Should the catalog use the whole width at 1920 pt? | No: one column of 1040, centred | Three columns are what 1280 pt shows. A fourth leaves a column empty beside every table, or stretches the table to 1248 |
| Does a look persist between launches? | No. It lasts for the session: in memory on the desktop, `sessionStorage` on the Web | `--view-state` holds what was arranged by hand; adding the look changes its meaning |
| Should the header follow the theme? | It stays dark in both appearances | Fixed today (`header.rs:12`), and one bar in all demos is the goal |
| Which control carries the accent fill? | Benchmark: Run. Catalog: Search sections. Mini OS: none on the desktop | One primary action per screen; a specimen's own default button belongs to its card |
| Is a benchmark's length a choice? | 300 frames | The number the screen already suggests (`ui_demo.rs:56`); `--bench=N` takes any |
| Does Return start a run? | Only on the focused button; ⌘Return from anywhere | Return in the name field reaches a default button |
| Does the folder `Notes` list files? | It opens the Notes app | A second list of the same notes would have to follow every edit |
| Do PDFs open? | No; the alert says what does | There is no PDF reader in the framework, and a fake page would mislead |
| Card heights: equal, ragged or masonry? | Equal within a line | Masonry breaks reading order |
| Code font on the Web | The bundled font: the Web loads no system fonts (`crates/ui-text/src/lib.rs:642`) | A font file adds to every download; `Copy` and line breaks work the same |
| A page offset saved by an older version now lands earlier in the page | Accepted; it loads without error | The state holds an offset, not a section (`catalog/mod.rs:349`) |
| Mini OS Blue (`#2f6fde`) is not the catalog's Blue (`#3b6cf6`) | Both stay; the colour chosen is carried exactly | In Big Sur the catalog's blue is the Default swatch, and two swatches would show as chosen |
| Real screen readers, real users, Windows, Linux | Not covered; reported as unconfirmed | No access in this stage |

This plan is wrong if a surface composites translucent fills in a third way. Check first: unit A's `linear_grounds_match_the_renderer`, then the selected section's contrast on a snapshot, before any other widget is changed.
