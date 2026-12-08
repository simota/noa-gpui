# Design: interactions a downstream desktop app lost on 0.3.1

A desktop app ("Roa") moved to noa-gpui 0.3.1 and lost eight interactions. This plan gives each one a public API, the behaviour, the files, the tests and the docs, and splits the work into five units that edit disjoint files so they can be built in parallel worktrees. Status: planned. When the last unit lands, mark it implemented here (as [inner-windows.md](inner-windows.md) does).

No dependency changes: every item works with the workspace's `winit` 0.30.13 (checked in its source, below). The repository keeps no CHANGELOG, so there is none to update.

## Claims in the request checked against the source

| Claim | Verdict |
|---|---|
| Right click / Ctrl-click is consumed by `UiTree`, which opens the menu and returns (`tree.rs` ~2961-2970) | Correct (`crates/ui-core/src/tree.rs:2958-2970`). Focus already moves to the table before the menu opens (`tree.rs:2948-2957`); only the selection does not |
| `TableView::context_menu` returns only the header column chooser (~3849) | Correct (`crates/ui-core/src/widgets/table.rs:3849-3852`). Shift+F10 also reaches it: the tree asks at the widget's top-left corner (`tree.rs:3029-3037`), which is the header |
| No public API maps a point to a cell | Correct: `cell_at` is private (`table.rs:2388`) |
| `drive_find` targets only TextView, TextArea, LogView (~318-335) | Correct (`crates/ui-core/src/widgets/find.rs:318-335`) |
| **`FindStatus::sync/apply` take `&mut Editable`** | **Wrong.** `FindStatus` is a plain result struct (`find.rs:149-157`). `sync`/`apply` belong to `Finder`, which is itself `pub(crate)` (`find.rs:159-310`) |
| `Editable` is `pub(crate)` (~64) | Correct (`crates/ui-core/src/widgets/editable.rs:64`) |
| `TextEditor::handle_key` ~246-336 | Correct (`crates/ui-core/src/text_edit.rs:246-336`) |
| How "Apple" is decided | At run time, by `Modifiers::command_is_meta` (`crates/ui-core/src/event.rs:27-31`), which the platform sets from `cfg!(target_vendor = "apple")` on desktop and from `navigator.platform` on the Web (`crates/ui-platform/src/input.rs:189-199`). `Modifiers::control()` (`event.rs:48-51`) is "Ctrl held as a key of its own", true only on Apple. Core code uses these flags, never `cfg` |
| (not claimed, found) | Multi-line Cmd+Up/Down does nothing today: `Editable` hands them to `handle_key` (`editable.rs:412-419`), which ignores Up/Down in multi-line text (`text_edit.rs:291`). Off Apple, Ctrl+Home/End go to the visual line's ends, not the document's (`editable.rs:412-418`) |
| TabView strings at `panes.rs` ~1452-1453, ~1570, ~1579 | Correct (`crates/ui-core/src/widgets/panes.rs:1452-1453, 1570, 1579`); also `"Unsaved changes"` at `panes.rs:1558` |
| FindBar strings at `find.rs` ~407-408, ~596-597 | Correct (`find.rs:407-408`, `find.rs:596-597`); also `"All"` (`find.rs:598`), the status texts (`find.rs:466-480`) and the accessible label `"Find"` (`find.rs:976`) |
| `badge_tone` / `set_badge_tone` take only `Tone` (~68, ~605) | Correct (`crates/ui-core/src/widgets/outline.rs:68, 605`) |
| `Event` has no magnify (~189-233) | Correct; the enum spans `event.rs:189-302` |
| winit has `PinchGesture` | Correct, but **macOS and iOS only** (`winit-0.30.13/src/event.rs:280-294`). Windows, Linux and the Web get no pinch from winit 0.30 |
| winit `with_name(app_id, app_id)` for X11 and Wayland | Correct, with a catch: `WindowAttributesExtX11::with_name` and `WindowAttributesExtWayland::with_name` both exist on Linux with the default features and both write the same field (`winit-0.30.13/src/platform/x11.rs:212`, `platform/wayland.rs:113`). Call one, fully qualified, or the method call is ambiguous |
| Cursors | Resolved by `UiTree::cursor` (`tree.rs:3147-3174`): the captured widget, else the first ancestor of the hit widget whose `Widget::cursor` returns `Some`. No widget returns `Cursor::Pointer` today, and the stylesheet has no `cursor` property (`docs/styling.md`, `StylePatch` at `crates/ui-core/src/styling.rs:165-202`) |

## 1. TableView per-cell context menu

**API**

```rust
// crates/ui-core/src/event.rs, in enum Event
/// A secondary press at `pos`: the secondary button, or Ctrl with the primary button on
/// Apple platforms. Bubbles from the widget under the pointer after focus moved and
/// before the context menu is looked up, so a widget can select what is under the
/// pointer first. Not recorded: it follows from the `PointerDown`.
ContextPress { pos: Point },

// crates/ui-core/src/widgets/table.rs
/// Emitted when an item of a [`TableView::cell_menu`] is chosen: the data row and
/// column of the cell, and the chosen item's depth-first index (see [`MenuItem::submenu`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellMenuChosen { pub row: usize, pub column: usize, pub index: usize }

impl TableView {
    /// A context menu for each cell: `menu(row, column)` (data row, column index) gives
    /// its items (none: no menu).
    pub fn cell_menu(mut self, menu: impl Fn(usize, usize) -> Vec<MenuItem> + 'static) -> Self;
    /// The cell whose menu is open, as (data row, column).
    pub fn menu_cell(&self) -> Option<(usize, usize)>;
}
```

Re-export `CellMenuChosen` in `crates/ui-core/src/widgets/mod.rs` (`pub use table::{…}`, line 158). `Event::position` returns `pos` for `ContextPress`.

**Behaviour**

- Tree (`tree.rs:2958-2970`): when the press is secondary and something is hit, bubble `Event::ContextPress { pos }` from the hit widget, hit-test again (the handler may have changed the tree, as the code already does after dismissing overlays), then call `context_menu_at` as today. Because the selection changes before `context_menu` is asked, a menu builder that reads the app's selection sees the new one.
- TableView, only when `cell_menu` is set, on `ContextPress` over a data cell (not the header, not a group row, not the row-number or checkbox columns):
  - cell selection mode (`cell_selection`): if the selected range holds more than one cell and contains the clicked cell, keep it; otherwise focus and select only that cell (`focus_cell(pos, column, false)`, which emits `CellSelectionChanged`).
  - row selection mode: if more than one row is selected and the clicked row is one of them, keep them; otherwise select only that row (emits `RowSelectionChanged`).
  - An in-place edit in progress is committed first, as a primary press on another cell does (`cell_press`, `table.rs:2511`). Calls `set_handled`.
- `context_menu(&self, local)`: the header with `column_chooser` keeps returning the column menu. Over a data cell, with `cell_menu` set, call `menu(row, column)`; if not empty, remember the cell in a `Cell<Option<(usize, usize)>>` (as `OutlineView::menu_item`, `outline.rs:322`) and return the items.
- `Event::MenuClosed`: if a cell was remembered, take it and emit `CellMenuChosen { row, column, index }` when `chosen` is `Some`, then `set_handled`; only otherwise run the column-chooser branch (`table.rs:4546`). A dismissed menu (`None`) clears it too.
- Keyboard: on `Key::ContextMenu`, or `Key::F10` with Shift, while `cell_menu` is set, the table handles the key itself (as `OutlineView` does, `outline.rs:1414-1436`): the target is the focused cell in cell mode, or the lead row and the first visible column in row mode; with no target it first focuses the first visible data cell. It reveals the cell and opens the menu with `cx.open_menu(items, Placement::At(bottom-left of the cell in window coordinates), 0.0, None)`.

**Tests** (`crates/ui-core/tests/data.rs`, next to `an_outline_item_menu_opens_for_the_row_under_the_pointer_and_says_which_row`, `data.rs:1546`)

- Acceptance: right-click an unselected cell; the builder was called with that cell's (row, column), the cell is now focused and selected, `CellSelectionChanged` was emitted; choosing an item emits `CellMenuChosen { row, column, index }`.
- Several cells selected, right-click inside the range: the range is kept; right-click outside it: only the clicked cell is selected.
- Row mode: the same two cases with rows.
- Shift+F10 opens the focused cell's menu; a choice emits `CellMenuChosen` for it.
- A table without `cell_menu`: right-click changes nothing (selection unchanged), the header column chooser still opens and still emits `ColumnVisibilityChanged`.
- `crates/ui-core/tests/tree.rs`: `ContextPress` bubbles from the hit widget before the menu opens, and is not sent for a primary press.

## 2. Find for editors an app builds on `TextEditor`

**Choice: (a), a public find engine that works on `&mut TextEditor`.** A `Findable` trait (b) would not help on its own: `drive_find` reaches widgets only through `UiTree::update::<T>`, which needs the concrete type, and the app would still have to rewrite searching, wrapping, regex replacement with `$1`, and read-only handling, which is the code that already exists in `Finder` (`find.rs:168-310`). (a) gives the app that code and leaves highlighting to it, as requested.

**API** (in `crates/ui-core/src/text_edit.rs`, beside `TextEditor`; `text_edit` is already a public module, so no re-export is needed)

```rust
/// What a FindBar asks, carried out on a TextEditor: the matches, the current one, and
/// replacing. Keep one next to the editor; draw `matches()` and `current()` yourself.
#[derive(Debug, Clone, Default)]
pub struct TextFinder { /* query, options, active, searched text, error, matches, current */ }

impl TextFinder {
    pub fn new() -> Self;
    /// With `read_only`, Replace and ReplaceAll only move to a match.
    pub fn apply(&mut self, editor: &mut TextEditor, read_only: bool, action: &FindAction) -> FindStatus;
    /// Search again if the editor's text changed since; returns whether the matches changed.
    pub fn sync(&mut self, editor: &TextEditor) -> bool;
    pub fn matches(&self) -> &[Range<usize>];
    pub fn current(&self) -> Option<usize>;
    pub fn status(&self) -> FindStatus;
    pub fn is_active(&self) -> bool;
}
```

**Changes**

- `TextFinder` takes over `Finder` (`find.rs:159-310`), and owns the match ranges and the current index that now live in `Editable::found` / `found_current` (`editable.rs:85-86`). `Editable` gets `pub finder: TextFinder` instead, and `Editable::shape` reads `finder.matches()` / `finder.current()` (`editable.rs:220-231`). One copy of the matches.
- `TextView::find` / `TextArea::find` call `self.edit.finder.apply(&mut self.edit.editor, self.edit.read_only, action)`; `found_ranges` / `current_found` keep their signatures and delegate.
- `compile` and `expand` (`find.rs:37`, `find.rs:83`) move to `text_edit.rs` as `pub(crate)`; `find.rs` keeps `pub(crate) use crate::text_edit::compile;` so `log_view.rs:10` compiles unchanged. `find_matches` and `replace_all` stay in `find.rs` (public paths unchanged).
- `drive_find` keeps its signature. Its docs and `FindBar`'s point app editors to `TextFinder` with the handler an app writes (the bar's own methods are already public):

```rust
if message.source == bar && let Some(action) = message.downcast_ref::<FindAction>() {
    let status = tree
        .update::<MyEditor, _>(editor, |e, cx| { cx.request_paint(); e.finder.apply(&mut e.editor, false, action) })
        .unwrap_or_default();
    if *action == FindAction::Close {
        tree.set_hidden(bar, true);
        tree.set_focus(Some(editor));
    } else {
        tree.update::<FindBar, _>(bar, |b, cx| b.set_status(cx, status));
    }
}
```

**Tests**

- `#[cfg(test)]` in `text_edit.rs`: `TextFinder` on a bare `TextEditor`: search selects the first match after the caret; Next/Previous wrap; Replace with a regex group; ReplaceAll counts; read-only replace only moves; `sync` after an edit refreshes matches; `Close` clears them.
- `crates/ui-core/tests/inputs.rs`: the existing TextView/TextArea find tests pass unchanged; add one that drives a `FindBar` against a small test widget holding a `TextEditor` + `TextFinder` with the handler above.

## 3. TextEditor keys

All in `TextEditor::handle_key` (`text_edit.rs:246-336`), deciding "Apple" from `modifiers.command_is_meta` as the function already does (`apple`, `text_edit.rs:253`). `mac_ctrl` below means `modifiers.control() && !modifiers.command && !modifiers.alt`.

| Keys | Where | Effect |
|---|---|---|
| Cmd+Up / Cmd+Down, multi-line | Apple | caret to 0 / `text.len()`; Shift extends |
| Ctrl+Home / Ctrl+End | not Apple (`command && !apple`) | caret to 0 / `text.len()`; Shift extends (single- and multi-line) |
| Ctrl+B / Ctrl+F | `mac_ctrl` | as ArrowLeft / ArrowRight without word or line movement; Shift extends |
| Ctrl+P / Ctrl+N | `mac_ctrl` | single-line: as ArrowUp / ArrowDown (to 0 / end). Multi-line: returned as `KeyOutcome::vertical` for the widget that owns the layout; Shift extends |
| Ctrl+H / Ctrl+D | `mac_ctrl` | `backspace(false)` / `delete_forward(false)` |
| Ctrl+K | `mac_ctrl` | delete the selection if any, else from the caret to the paragraph's end (`line_end`), or the line break when the caret is already there (Cocoa's `deleteToEndOfParagraph:`) |
| Ctrl+U | `mac_ctrl` | delete the selection if any, else from the paragraph's start to the caret (as Cmd+Backspace, `text_edit.rs:308-311`) |

```rust
// text_edit.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyOutcome {
    pub handled: bool,
    pub changed: bool,
    /// The key asks for a move by one visual line, which needs layout: the widget does
    /// it (`handled` is true).
    pub vertical: Option<VerticalMove>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerticalMove { pub down: bool, pub extend: bool }
```

`Editable` (`editable.rs:405-427`): exclude Home/End with `modifiers.command` from `move_vertically` as Cmd+Up/Down are already excluded, so Ctrl+Home/End reach `handle_key`; when `outcome.vertical` is `Some`, call `move_vertically` with ArrowUp/ArrowDown and its `extend`. `Editable::refuses` (`editable.rs:444-457`) counts `mac_ctrl` B/F/P/N as navigation, so read-only text moves and refuses K/U/H/D.

**Tests**: `#[cfg(test)]` in `text_edit.rs` (with `Modifiers::on_apple()` / `Modifiers::elsewhere()`, as the tests at `text_edit.rs:660-735` do): every row above, with and without Shift; Ctrl+K at a line end deletes the break; on non-Apple modifiers Ctrl+K/B/F do nothing to the text. `crates/ui-core/tests/text.rs`: in a `TextArea`, Cmd+Down then Shift+Cmd+Up selects all; Ctrl+N moves down one visual line of wrapped text and Shift+Ctrl+P extends back; non-Apple Ctrl+End reaches the end of a multi-paragraph text; read-only `TextView` ignores Ctrl+K.

## 4. Replaceable built-in strings

**Choice: setters on the widget, English by default.** This is the shape the code already has for its own text (`CommandPalette::placeholder` / `empty_text`, `command_palette.rs:465-472`; `FileDropZone::title`, `file_drop.rs:72`). A tree- or theme-wide `UiStrings` was considered and rejected for now: `Widget::tooltip` and `Widget::accessibility` take `&self` with no context (`crates/ui-core/src/widget.rs:140,196`), so a tree-level table cannot reach the very strings asked for without new plumbing through `tree.rs`, and `Theme` is a visual value compared on every `set_theme` (`tree.rs:1837-1841`). Setters also add no exported type (see "Units" for why that matters).

```rust
// crates/ui-core/src/widgets/panes.rs
impl TabView {
    pub fn close_tab_tooltip(mut self, text: impl Into<String>) -> Self;     // "Close Tab"
    pub fn new_tab_tooltip(mut self, text: impl Into<String>) -> Self;       // "New Tab (Cmd/Ctrl+T on the tab bar)"
    /// The accessible name of each close button; `{title}` is replaced by the tab's title.
    pub fn close_tab_label(mut self, template: impl Into<String>) -> Self;   // "Close {title}"
    pub fn new_tab_label(mut self, text: impl Into<String>) -> Self;         // "New Tab"
    pub fn unsaved_changes_label(mut self, text: impl Into<String>) -> Self; // "Unsaved changes"
}

// crates/ui-core/src/widgets/find.rs
impl FindBar {
    /// Also the bar's accessible name.
    pub fn find_placeholder(mut self, text: impl Into<String>) -> Self;    // "Find"
    pub fn replace_placeholder(mut self, text: impl Into<String>) -> Self; // "Replace"
    pub fn done_label(mut self, text: impl Into<String>) -> Self;          // "Done"
    pub fn replace_label(mut self, text: impl Into<String>) -> Self;       // "Replace"
    pub fn replace_all_label(mut self, text: impl Into<String>) -> Self;   // "All"
    /// The count shown after the query (not asked while the query is empty). Default:
    /// "Invalid", "{n} replaced", "No results", "{i} of {n}", "{n} found" (`find.rs:466-480`).
    pub fn status_text(mut self, text: impl Fn(&FindStatus) -> String + 'static) -> Self;
}
```

- `FindBar` then holds a `Box<dyn Fn>`: replace `#[derive(Debug)]` with a hand-written `Debug` (as `OutlineView` does, `outline.rs:326`).
- The Done / Replace / All buttons have fixed widths (`DONE_W`, `ACTION_W`, `find.rs:345-346`); make those minimums and widen a button to its label's measured width plus padding, so longer translations fit.
- `"Aa"`, `"W"`, `".*"` are symbols, not words: unchanged.

**Tests**: `crates/ui-core/tests/layout.rs` (TabView's tests live there): with every setter used, the close and new-tab tooltips and the accessibility items' labels and description carry the given text, `{title}` filled in; without them, the English defaults. `crates/ui-core/tests/inputs.rs`: the FindBar's accessible label and description follow `find_placeholder` and `status_text`; a long `done_label` widens the Done button (a press at its new left edge emits `FindAction::Close`).

**Other hard-coded user-visible English in noa-gpui-core widgets** (surveyed; out of scope, each lives in a file another unit owns or would add surface for one string): `alert.rs:182,188` OK/Cancel; `button.rs:528` Help; `chart.rs:326` Total; `color.rs:324`; `date_picker.rs:187-200` months and weekday initials, `567-568,1259` AM/PM; `desktop.rs:691` Close/Minimize/Zoom, `959` "Restore {title}"; `fields.rs:204-209` recent-searches menu; `panel.rs:283` Close; `rule_editor.rs:368,609-614,792`; `shortcut_recorder.rs:21-22,300,304`; `standard_panels.rs:29,68,92,96,132`; `table.rs:2379` Loading, `4591-4598` "Select all rows" / "Select {…}"; `toolbar.rs:78,415` Search; `webview.rs:193`. Already replaceable today: `CommandPalette` (`placeholder`, `empty_text`), `FileDropZone::title`.

## 5. OutlineItem badge in any color

```rust
// crates/ui-core/src/widgets/outline.rs
impl OutlineItem {
    /// Draw the badge as a solid pill in `color`, its text white or dark, whichever
    /// reads better on it. Takes precedence over `badge_tone`.
    pub fn badge_color(mut self, color: Color) -> Self;
    pub fn badge_fill(&self) -> Option<Color>; // the getter; `badge_color` is the builder
}
impl OutlineView {
    /// `None` goes back to the tone, if any, else the gray pill.
    pub fn set_badge_color(&mut self, cx: &mut UpdateCx, item: usize, color: Option<Color>);
    pub fn badge_color(&self, item: usize) -> Option<Color>;
}
```

- Add `badge_color: Option<Color>` to `OutlineItem`, `Node` (`outline.rs:156-166`), `flatten`, `Draft::new` and `OutlineView::items` (`outline.rs:706-717`) so it survives a round trip.
- Paint (`outline.rs:1586-1630`): a third branch before the tone branch. Fill: the color (faded as the others). Text: `theme::on_fill(theme::over(color, ground))`, where `ground` is the row's background (the selected fill on a selected row, else the surface or sidebar). Both helpers exist and are public (`crates/ui-core/src/theme.rs:573-586`); `theme.rs` is not edited. The color is kept on selected rows (it carries meaning, like Finder tags).

**Tests**: a new `#[cfg(test)] mod tests` in `outline.rs` (keeping `crates/ui-core/tests/data.rs` to unit `tree-input`): a pure helper `badge_look(color, ground) -> (Color, Color)` gives white text on a dark fill and `DARK_INK` on light yellow; `badge_color` wins over `badge_tone`; `set_badge_color(None)` falls back to the tone; `items()` keeps the color.

## 6. Trackpad pinch

```rust
// crates/ui-core/src/event.rs, in enum Event
/// A pinch on a trackpad at `pos`: the content under it should scale by `1.0 + delta`
/// (positive zooms in). Routed like `Wheel`. Reported on macOS only (winit 0.30).
Magnify { pos: Point, delta: f32 },
```

- `Event::position` returns its `pos`.
- Tree (`tree.rs:3003-3009`): the same arm as `Wheel`: hide the tooltip and hover card, hit-test, bubble.
- Recording (`crates/ui-core/src/recording.rs`): recorded (`Step::new`, `recording.rs:43-54`), written as `magnify <x> <y> <delta>` and read back, beside `wheel`.
- Platform (`crates/ui-platform/src/input.rs:34`): `WindowEvent::PinchGesture { delta, .. }` becomes `Event::Magnify { pos: cursor, delta: delta as f32 }`, nothing without a cursor position or when `delta` is not finite (winit documents NaN). Put the mapping in a small function `fn magnify(cursor: Option<Point>, delta: f64) -> Option<Event>` so it is tested without building a `WindowEvent` (a `DeviceId` needs `unsafe` there). `app.rs:942` and `windows.rs:163` already dispatch whatever `translate` returns.

**Tests**: `crates/ui-core/tests/tree.rs`: `Magnify` reaches the widget under the pointer and bubbles to an ancestor that handles it; it hides an open tooltip. `crates/ui-core/tests/recording.rs`: a recording with a magnify step writes and parses back equal. `#[cfg(test)]` in `crates/ui-platform/src/input.rs`: `magnify` maps, drops NaN and a missing cursor.

## 7. Wayland app_id

```rust
// crates/ui-platform/src/app.rs
pub struct AppOptions {
    /// Linux: the Wayland app_id and the X11 WM_CLASS of every window, matched by the
    /// desktop to the app's `.desktop` file. `None` leaves winit's default. Ignored
    /// elsewhere.
    pub app_id: Option<String>,
    // …
}
impl AppOptions {
    pub fn app_id(mut self, id: impl Into<String>) -> Self;
}
```

- `AppOptions::new` sets `None`. In `AppOptions::window_attributes` (`app.rs:82-95`), under `#[cfg(target_os = "linux")]` (the crate's Linux convention), call `winit::platform::wayland::WindowAttributesExtWayland::with_name(attributes, id, id)` fully qualified; it sets the field X11 reads too.
- Secondary windows (`crates/ui-platform/src/windows.rs:32-48`): `SecondaryWindow::open` takes `app_id: Option<&str>` and applies the same; its caller (`app.rs:741`) passes `self.options.app_id.as_deref()`.

**Tests**: the existing `#[cfg(test)]` module in `app.rs` (`app.rs:1447`): `AppOptions::new("x").app_id("com.example.roa")` keeps it, `new` leaves `None`. The Linux branch is compile-checked from macOS (`cargo check … --target x86_64-unknown-linux-gnu` was run while writing this plan and passes on the current tree). Not automated: that a compositor shows it (manual: `WAYLAND_DEBUG=1` prints `xdg_toplevel.set_app_id`).

## 8. Opt-in pointer cursor

**Choice: a `cursor` property in Noa Style**, not a `Theme` flag. The stylesheet already selects widgets by type, class and state, so the app chooses exactly which widgets get the hand, and no list of "pressable" types has to be built into the tree. A `Theme` flag would need that list (by accessibility role or a new `Widget` method) and is a visual value compared on every `set_theme`. Default stays the arrow: no rule, no change.

```css
Button, Pressable, Checkbox, RadioGroup, Switch, Disclosure,
PopUpButton, PullDownButton, ComboButton, SegmentedControl { cursor: pointer; }
```

- `StylePatch` (`styling.rs:165-202`) gets `pub cursor: Option<Cursor>` (`StylePatch` has a private field, so this breaks no struct literal). Values: `default`, `pointer`, `text`, `crosshair`, `move`, `grab`, `grabbing`, `not-allowed`, `ew-resize`, `ns-resize`, `nwse-resize`, `nesw-resize`, `col-resize`, `row-resize` (the `Cursor` variants, `event.rs:156-172`); anything else is a `StyleError`. Not an inherited text property (no `TextProperty` bit); `affects_layout_differently` ignores it.
- `UiTree::cursor` (`tree.rs:3154-3173`): per node, from the hit widget up, `widget.cursor(local, size)` first, then the node's resolved `cursor`. So a text field's I-beam inside a styled container still wins, and a label inside a `Button` gets the button's pointer. Disabled and captured cases unchanged.
- Parts drawn inside one widget (TabView close buttons, FindBar buttons, table header) are not nodes and keep the arrow.

**Tests**: `crates/ui-core/tests/styling.rs`: parsing each value and rejecting an unknown one. `crates/ui-core/tests/cursor.rs`: no rule gives `Default`; `Button { cursor: pointer }` gives `Pointer` over a button and over its child; a widget's own cursor beats the style of the same node and of ancestors; a disabled button gives `Default`; `:hover` rules apply.

**Docs**: `docs/styling.md`: a **Pointer:** bullet in "Currently supported", a `cursor` row in "Applying to Widgets", and the rule above as the recommended opt-in.

## Units

Each file belongs to exactly one unit. The shared files and who owns them: `event.rs`, `tree.rs`, `recording.rs`, `styling.rs`, `widgets/mod.rs`, `tests/data.rs`, `docs/styling.md` → `tree-input`; `text_edit.rs`, `widgets/editable.rs`, `widgets/find.rs` → `text-editing`; `docs/feature-map.md` → `docs-map`. Items 1, 6 and 8 all need `tree.rs` and items 2, 3 and 4 share `text_edit.rs`, `editable.rs` and `find.rs`, so each set is one unit. No unit edits `crates/ui-core/src/lib.rs` or `theme.rs`, and only `tree-input` adds a name to `widgets/mod.rs` (items 2 and 4 were shaped to need none: `TextFinder` sits in the public `text_edit` module, the strings are setters).

| id | items | files it may edit | done checks | tier |
|---|---|---|---|---|
| `tree-input` | 1, 6, 8 | `crates/ui-core/src/{event,tree,recording,styling}.rs`, `crates/ui-core/src/widgets/{table,mod}.rs`, `crates/ui-platform/src/input.rs`, `crates/ui-core/tests/{tree,data,cursor,styling,recording}.rs`, `docs/styling.md` | `cargo test -p noa-gpui-core`; `cargo test -p noa-gpui-platform --features native --lib input`; `cargo bench -p noa-gpui-core --bench table` | deep |
| `text-editing` | 2, 3, 4 | `crates/ui-core/src/text_edit.rs`, `crates/ui-core/src/widgets/{editable,find,text_view,text_area,panes}.rs`, `crates/ui-core/tests/{text,inputs,layout}.rs` | `cargo test -p noa-gpui-core`; `cargo bench -p noa-gpui-core --bench text_view` | deep |
| `outline-badge-color` | 5 | `crates/ui-core/src/widgets/outline.rs` | `cargo test -p noa-gpui-core --lib outline`; `cargo test -p noa-gpui-core --test data` | light |
| `linux-app-id` | 7 | `crates/ui-platform/src/{app,windows}.rs` | `cargo test -p noa-gpui-platform --features native --lib app`; `cargo check -p noa-gpui-platform --features native --target x86_64-unknown-linux-gnu`; `RUSTFLAGS="-D warnings" cargo clippy -p noa-gpui-platform --features native --target x86_64-unknown-linux-gnu` | light |
| `docs-map` | feature-map rows for 1-8 | `docs/feature-map.md` | `cargo test -p noa-gpui-core --test conventions`; after the others merge, each API name it writes exists (`rg -n 'fn cell_menu\|enum Event\|ContextPress\|Magnify\|struct TextFinder\|struct VerticalMove\|fn status_text\|fn close_tab_tooltip\|fn badge_color\|fn app_id' crates`) | light |

Every unit also runs, before it reports done: `cargo fmt --all --check` and `RUSTFLAGS="-D warnings" cargo clippy --workspace --exclude web --features demo/native --all-targets` (the repository's own check, `scripts/verify.sh`). `tree-input` and `linux-app-id` also run `cargo clippy -p web -p demo --target wasm32-unknown-unknown --features web/webgpu`, since they edit platform code that is built for the Web. After all five merge: `./scripts/verify.sh` (outside a sandbox: its GPU tests need an adapter).

`docs-map` text, row by row (merge it last; every path it names already exists):

- Widget Tree row: add "the press that opens a context menu (`Event::ContextPress`), trackpad pinch (`Event::Magnify`)".
- Pointer shape row: add "the stylesheet's `cursor` property" and `crates/ui-core/src/styling.rs` to Code.
- Layout containers row: add "`close_tab_tooltip` / `new_tab_tooltip` / `close_tab_label` / `new_tab_label` / `unsaved_changes_label`".
- Text widgets row: add "`TextEditor` keys (Cmd+Up/Down, Ctrl+Home/End, macOS Ctrl+K/U/H/D/B/F/P/N, `KeyOutcome::vertical`)".
- Additional input components row: add "`TextFinder` for editors built on `TextEditor`; FindBar text setters".
- Data display row: add "Table `cell_menu` / `CellMenuChosen`", "badge tones, colors (`badge_color`) and status dots", and `` `#[cfg(test)]` in `widgets/outline.rs` `` to Tests.
- App shell row: add "`AppOptions::app_id` (Wayland app_id / X11 WM_CLASS), pinch from `WindowEvent::PinchGesture`" and `` `#[cfg(test)]` in `crates/ui-platform/src/app.rs` `` to Tests.
- Recording row: add "pinch (`magnify`) steps".

## Semver

`Event` gains two variants, `KeyOutcome` and `AppOptions` gain a public field. Downstream code that matches `Event` without `_` or builds those structs with a full literal stops compiling, so the release after these units is 0.4.0. No unit changes the version; that belongs to the release commit.

## Not included

A tree- or theme-wide string table or locale; the strings listed under item 4 as out of scope; Ctrl+A/E, Ctrl+T, Ctrl+O, Ctrl+Y and a kill ring; mapping Ctrl+wheel to `Magnify` on Windows, Linux or the Web; rotation and other gestures; per-part pointer cursors inside a widget; catalog examples for the new APIs (no new widget, so `conventions.rs` asks for none).

## Open questions and the default taken

1. Shift+F10 in a row-selection table: which column does the cell menu get? Default: the first visible column.
2. With `cell_menu` set, Shift+F10 opens the cell menu, so the keyboard no longer reaches the column chooser (a right click on the header still does). Default: accept.
3. Right click on group rows or the row-number and checkbox columns: no cell menu. Default: none; an app that wants one asks.
4. No generic `drive_find` for app widgets (it would add an export and a second dispatch path). Default: the documented six-line handler.
5. Strings are set when the widget is built; switching language at run time means rebuilding the TabView / FindBar. Default: builder setters only, no `set_*` with `UpdateCx`.
6. Pinch exists on macOS only. Default: no emulation elsewhere; apps that zoom on Ctrl+wheel read `Wheel` and the modifiers themselves.
7. `badge_color` versus `badge_tone` when both are set. Default: the color wins; clearing it brings the tone back.
8. `app_id` also names secondary windows. Default: yes, every window of the app carries the same id.

## Where this plan breaks

- **If bubbling `ContextPress` makes an existing widget act on a right click.** Every widget ignores events it does not match today (`_ => {}`), so none should. Check: `cargo test -p noa-gpui-core` in `tree-input`, which runs every widget's tests with the new event in the tree's path; any change in a non-table test is the sign.
- **If `Editable` holding a `TextFinder` costs a keystroke.** The finder searches only on find actions, as `Finder` does now. Check: `cargo bench -p noa-gpui-core --bench text_view`, which fails over 16 ms per frame.
- **If the units are not disjoint after all**, for example an implementer finds `CellMenuChosen` or a FindBar string needs `crates/ui-core/src/lib.rs`. The rule then is to stop and report, not to edit a file another unit owns.
