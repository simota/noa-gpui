# A table of 10,000,000 rows: selecting all and sorting

Status: implemented. Baseline: commit `52c89de` (0.4.0 plus the table find, sort and column changes merged in #44).

## Goals, fixed before the change

| Item | Definition |
|---|---|
| Target 1 | At `BENCH_ROWS=10000000`, the `select all` frames of `crates/ui-core/benches/table.rs` (Cmd+A and a plain click, alternating; each frame is dispatch plus `UiTree::prepare`) are at least 100 times faster: baseline median of p50 ÷ new median of p50 ≥ 100, and the same for max |
| Target 2 | The same bench passes its own rule at 10,000,000 rows: no frame of any interaction over 16 ms. At baseline it fails every run (`select all` max 23–33 ms) |
| Target 3 (set after the first two were met, from the next-largest limit) | Sorting 10,000,000 rows by a number column, which took 5 s and 84% of which was the table's own sort of row indices (the rest is reading the keys from `TableData`), takes at most a quarter of that time |
| Kept | The same selected ids, count, anchor, lead and messages after any sequence of operations; the same row order for every sort (stable, NaN last in both directions, `f64::total_cmp` otherwise, texts by bytes); no other interaction or sort slower beyond noise; the full `./scripts/verify.sh` |
| Out of scope, said so | Filtering and the first read of sort keys are bound by `TableData::cell` (the bench formats a string per cell): not changed |

## What limited it

- `Selection` (shared by TableView, OutlineView, CollectionView and BrowserView) kept one `bool` per id. Cmd+A wrote all 10,000,000 marks and the next click cleared them: O(rows) per frame.
- `apply_sort` sorted row indices with a comparator that read `keys[a]` and `keys[b]` from an 80 MB array. Measured alone: 3.98 s of the 4.73 s sort at 10,000,000 rows. Each comparison is a cache miss once the keys outgrow the cache.

## The change

- **Selection with inverted marks** (`crates/ui-core/src/widgets/rows.rs`). When Cmd+A selects every id (the shown order is all ids, as in an unfiltered view), the marks are inverted instead of set: a mark then means "unselected since". Clearing, clicking and Cmd/Shift-clicking touch only the ids they change. Resize, retain, remap and listing the ids keep their old costs. Selecting all in a filtered or grouped table still marks each shown row.
- **Sorting packed pairs** (`sort_runs` in `crates/ui-core/src/widgets/table.rs`). Each row is sorted as `(prefix, class | id)`, 16 bytes laid side by side. A number's prefix is its `total_cmp` order as a `u64`, with NaN as `u64::MAX` in both directions: one stable `sort_by_key`. A text's prefix is its first 8 bytes, zero-padded, and its class is its length up to 8 (9 for longer texts). Equal prefixes are settled by class, and the full texts are read only when both texts are longer than 8 bytes. Later keys are read only on a full tie.

Rejected on the way: a direct single-key tie comparison. It did not fix the 14–16% slowdown of the 4-value Kind column. The cause was reading the `String` of each tied row, and the length class removed that read.

## Results (same machine, interleaved runs of both binaries, 5 runs each)

Medians of 5 runs, with the range in brackets. Baseline is `52c89de` built with the same bench file.

| Rows | Measure | Baseline | New | Ratio |
|---|---|---|---|---|
| 10,000,000 | `select all` p50 | 15.87 ms [15.65–16.30] | 0.013 ms [0.013–0.023] | 1220× (worst pair 680×) |
| 10,000,000 | `select all` max | 28.51 ms [27.51–31.42] | 0.043 ms [0.039–0.071] | 663× (worst pair 387×) |
| 10,000,000 | Runs within 16 ms per frame | 0 of 5 | 5 of 5 | |
| 10,000,000 | Sort by Size (number) | 5142 ms | 1371 ms | 3.75× |
| 10,000,000 | Sort by Name / Kind (text) | 7778 / 2067 ms | 4742 / 1232 ms | 1.64× / 1.68× |
| 10,000,000 | Peak RSS of the bench | 817 MB | 999 MB | +22% |
| 1,000,000 | `select all` p50 / max | 0.720 / 2.267 ms | 0.013 / 0.047 ms | 55× / 48× |
| 1,000,000 | Sort by Size / Name / Kind | 163 / 400 / 105 ms | 108 / 314 / 103 ms | 1.51× / 1.27× / 1.02× |
| 1,000,000 | Peak RSS | 91.7 MB | 105.9 MB | +15% |
| 100,000 | `select all` p50 | 0.068 ms | 0.013 ms | 5.2× |
| 100,000 | Sort by Size / Name / Kind | 13.2 / 24.5 / 9.3 ms | 10.1 / 23.7 / 9.4 ms | 1.31× / 1.03× / 0.99× |

Worst pair means the slowest new run compared with the fastest baseline run.

Scroll, click, range, keys and resize frames, and every filter, are the same within noise at every size (filter medians within ±1% at 100,000 and 1,000,000 rows, and from 0.99× to 1.08× at 10,000,000). At 1,000,000 rows the `select all` frame is 55×, not 100×, faster: the new frame (0.013 ms) is the cost of a click frame, so the remaining time is not the selection. The 100× target holds at 10,000,000 rows, where it was set.

Cost: a sort holds 16 bytes per row of pairs, plus the stable sort's scratch space, while it runs. That is the higher peak RSS above. Nothing stays allocated once the sort is done.

## Evidence that nothing changed

- `selection_matches_the_one_it_replaced_under_random_operations` (`crates/ui-core/src/widgets/rows/selection_model.rs`). It runs 2,000 seeds of 80 random operations (click with modifiers, move, Cmd+A, set, set_many, clear, unselect, retain, resize, remap, new orders, ids past the end, lengths around 64) on the new `Selection` and on the 0.4.0 one, copied as `Reference`. After every operation it compares the return value, count, ids, `is_selected` for every id, anchor, lead, message and lead position, and checks that the touched span holds every mark. It fails unless every path on inverted marks was reached at least 20 times.
- `sorting_with_prefixes_orders_rows_as_comparing_their_keys_does` (`crates/ui-core/src/widgets/table.rs`). It runs 3,000 seeds of 1 to 3 keys over up to 60 rows with group rows, in both directions. Numbers include NaNs of both signs and other payloads, ±0, infinities, subnormals, ties and any bit pattern. Texts include shared 8-byte starts, NUL bytes, non-ASCII text and the empty text. Each sort is compared with the comparator sort it replaced.
- Detection power, by putting a bug in on purpose (the scripts are in the PR description):
  - Selection: 9 of 9 mutations caught (growing selects new ids, clear keeps the inversion, the shrink count ignores the inversion, retain walks only the touched span, a select loses the count, the ids ignore the inversion, growth not touched, Cmd+A leaves old marks, remap keeps the inversion).
  - Sort: 10 of 10 caught (NaN follows the direction, negative numbers not flipped, long texts treated as decided, padding with 0xff, number ties ignore later keys, an unstable sort, descending not reversed, class not reversed, decided ties ignore later keys, length not in the class).
  - One more sort mutation, "read the texts when only one side is long", is equivalent to the code (the short text is a prefix of the long one either way), so no test can catch it.
- `./scripts/verify.sh`: fmt, clippy, every workspace test, and the GPU tests on SwiftShader (this machine has no GPU adapter).

## Run it again

```sh
cargo test -p noa-gpui-core --lib widgets::   # includes both random tests
NOA_SELECTION_SEED=17 cargo test -p noa-gpui-core --lib selection_matches   # one seed
BENCH_ROWS=10000000 cargo bench -p noa-gpui-core --bench table
# Baseline with the same bench file:
git worktree add /tmp/base 52c89de
cp crates/ui-core/benches/table.rs /tmp/base/crates/ui-core/benches/table.rs
(cd /tmp/base && BENCH_ROWS=10000000 cargo bench -p noa-gpui-core --bench table)
```

## Limits and next steps

- Selecting all of a filtered or grouped table is still O(rows shown).
- Filtering 10,000,000 rows takes about 2 s, and the first read of sort keys about 0.6 s. Both are reading `TableData::cell`, which the table does not own. Going further needs either a cache of cell texts, with its invalidation and memory cost, or filtering spread over frames, which would change `set_filter_text` from synchronous to asynchronous.
- The random tests have no shrinking: a failure prints the seed and the full operation log.
- Measured on one 4-core Linux container. The ratios, not the absolute times, are the claim.
