# Filtering a table column by its values

Status: implemented. Baseline: commit `5e9b4f2` (after #45). This file fixed the goal and the completion conditions before the work; results are recorded at the end.

## The wall

- **Who and when.** A person working in a noa-gpui table of many rows (the README's "admin consoles, data tools… in-house business software"): a file list, orders, logs, a data grid. They want to see only some kinds of rows ("only Images and Movies", "everything but Archived", "the rows whose Region is blank") and then sort, select, copy or export them.
- **What they cannot do today.** `TableView` can filter only by words typed into a search box the app wires up (`set_filter_text`), or by a closure the app writes (`set_filter`). There is no way for the person to pick values of a column, no way to see what values a column has or how many rows each has, and no sign in the header that a column is narrowed. Every spreadsheet and data grid they know (AutoFilter, "filter by values") has it.
- **For the app developer.** Each app has to build its own value list, popover, state and persistence on top of `set_filter`, and cannot put a mark in the table's header.

## Scope

| Item | Definition |
|---|---|
| Users and purpose | People using a table built with noa-gpui narrow its rows to chosen values of one or more columns; developers turn it on with one builder call. |
| New capability | Choose which values of a column are shown, from a list of the values the column has (with row counts), from the column's header, without app code. |
| Entry points | `TableView::value_filters(true)`. Then: the header's menu (right click, the Menu key or Shift+F10 on a focused table) gains **Filter by Values…** and **Clear Filter**; the filter button in a header (shown on hover, always on a filtered column) opens the same panel. API: `set_hidden_values`, `hidden_values`, `clear_value_filter(s)`, `value_filtered_columns`, `column_values`. `TableColumn::filterable(false)` leaves a column out. |
| Flow | Open the panel under the column's header → optional search narrows the list → check / uncheck values or **Select All** → **OK** (Return) applies, **Cancel** / Escape leaves things as they were, **Clear Filter** shows every value again. The header shows a filled filter mark; the app's row count (`matching_row_count`) drops; reopening shows the same checks. |
| Inputs, outputs, state | The table owns, per column, the set of **hidden values** (cell text, exact). A row is shown when, in every value-filtered column, its cell's text is not hidden, and it passes `set_filter_text` and `set_filter`. Message `ValueFilterChanged { column }` when the person changes a filter. Saved in the table's `ViewState` (`hide<column>:` fields). |
| Why hidden values, not chosen values | Values that are not listed (beyond the list's limit, or added to the data later) stay visible rather than disappearing unnoticed — the model Google Sheets uses (`hiddenValues`). It also keeps the panel's state independent of the list it shows, so searching never forgets a check. |
| Contracts | No rows left after OK is allowed only by the API; the panel's OK is disabled when every listed value is unchecked and the list is complete. A filter on a hidden column keeps working. Group rows stay while a row under them is shown (as with the text filter). Rows hidden by the filter are unselected, as with `set_filter_text`. The panel lists the values of rows that pass every *other* filter, so the counts are what OK would show. |
| Limits | The panel lists at most 10,000 distinct values (sorted by the column's sort: numbers by value, text in letter order, blanks last); with more, it says so, and typing in its search box searches all rows again. |
| Keep | Existing header menu items and their order, `set_filter_text`/`set_filter` semantics, `is_filtered` (now also true with a value filter), sort/select/find/export over shown rows, view state of older versions (no `hide` field = no filter), 16 ms per frame on 100,000 rows. `clear_filter` keeps clearing only the text and the condition (so clearing a search box does not throw away the person's column filters). |
| Out of scope | Condition filters ("greater than", "between"), filter by color, a dropdown button permanently in every header. |

## Acceptance

1. With `value_filters(true)`, right-clicking a header lists **Filter by Values…**; choosing it opens a panel with the column's distinct values and counts, all checked (none filtered yet).
2. Unchecking values and pressing OK hides exactly the rows with those texts; `ValueFilterChanged` is emitted; the header shows the filter mark; reopening shows those values unchecked.
3. Two filtered columns combine (AND), and with `set_filter_text`; the second column's panel lists only values of rows the first lets through.
4. Search in the panel narrows the list; **Select All** acts on the listed values; checks made before a search survive it.
5. Cancel / Escape changes nothing; **Clear Filter** (in the panel or the header menu) shows every row again.
6. Keyboard only: Menu key on a focused table → menu → panel; Tab moves between search, list, and buttons; arrows / Space / Return work; the panel and its items have accessible names and roles.
7. A filter is saved with the table's view state and comes back; a saved state from before this change restores as before.
8. The catalog's 100,000-row Files table has it; its status line counts the rows shown.
9. Existing tests, conventions, clippy and the table benchmark pass.

## Results (on the final code of this change)

| # | Check | Evidence | Status |
|---|---|---|---|
| 1, 2 | Header menu → panel with values and counts; uncheck, OK hides those rows, emits `ValueFilterChanged`, reopens as left | `choosing_values_of_a_column_hides_the_rows_of_the_others`, `values_are_checked_and_applied_with_the_pointer` (pointer on rows and OK; tooltip on the filtered header) | done |
| 3 | Columns combine, with the filter text; a column's list counts only rows the others show | `value_filters_combine_with_each_other_and_with_the_filter_text`; breaking the "other filters only" rule fails it and one more test | done |
| 4 | Search, Select All on the listed values, checks kept across searches | `the_panel_searches_and_select_all_acts_on_the_values_listed` | done |
| 5 | Cancel, Escape and a press outside change nothing; Clear Filter (panel, menu) | `cancel_and_escape_leave_the_filter_as_it_was`, `values_are_checked_and_applied_with_the_pointer`, `the_keyboard_alone_filters_a_column` | done |
| 6 | Keyboard only; roles and names for assistive technology | `the_keyboard_alone_filters_a_column` (Menu key → submenu → panel → Tab/arrows/Space/Return); the panel's items are read through `accessibility_update` in every test | done |
| 7 | View state round trip, older state, clearing saved | `filters_are_saved_with_the_view_state_and_come_back`, `hidden_values_survive_the_view_state_text` | done |
| 8 | Catalog Files table (100,000 rows): status "80000 of 100000 rows · … filtered by Kind", also after restoring the view state | `the_files_table_filters_by_kind_and_its_status_counts_the_rows_shown` | done |
| 9 | `./scripts/verify.sh` (fmt, clippy `-D warnings`, workspace tests, GPU tests on SwiftShader), `cargo bench -p noa-gpui-core --bench table` | verify: ok; "every frame within 16 ms" | done |
| — | Past 10,000 values: note, search over every row, unlisted values stay shown | `past_the_list_limit_the_panel_says_so_and_searches_every_row` | done |
| — | OK refused when no value would be left | `ok_is_refused_when_no_value_is_left_checked` | done |

Rendered with the CPU renderer in the light and dark themes and with a search typed (not kept in the repository).

Time (release build, this container, best of 3; Kind of 5 values; `Cow::Owned` cells for the other columns):

| Rows | List Kind's values (panel opens) | Apply a filter | Next frame | Clear |
|---|---|---|---|---|
| 100,000 | 1.8 ms | 1.2 ms | 0.15 ms | 0.2 ms |
| 1,000,000 | 17.8 ms | 15.1 ms | 0.27 ms | 4.4 ms |
| 10,000,000 | 189 ms | 167 ms | 0.30 ms | 58 ms |

Each is once per action, not per frame; at 10,000,000 rows opening the panel or applying is a noticeable pause (as the text filter's already is).

Not verified: the Web builds in a browser (the panel is drawn by the same widget code, and its text input uses the same `Editable` as `TextField`), IME composition in the panel's search box on a real OS, and a real GPU.

Rollback: the feature is off unless an app calls `value_filters(true)`. Reverting the code leaves saved view states with `filtered:` / `hide<n>:` fields, which older versions ignore (unknown fields are skipped), so no data needs migrating either way.
