You are grading one anonymized code change submitted for the task below, in a Rust repository (noa-gpui, a UI framework). Grade only what the diff shows, against the rubric. Do not reward the length of comments or explanations, or any style beyond the rubric.

<task>
{TASK}
</task>

<rubric>
J1 (0-4): the fix is made where the behavior is decided, without special cases at call sites, duplicated logic or workarounds that only hide the symptom.
  4 = every problem fixed at its source, no duplication; 2 = a problem fixed elsewhere or with duplicated logic; 0 = no real fix.
J2 (0-3): the diff contains only changes the task needs; no lint suppression (`#[allow]`/`#[expect]`), no disabled or deleted tests; doc comments describing the changed behavior are updated.
  3 = all hold; 2 = one minor lapse; 1 = several lapses; 0 = suppression, disabled/deleted tests, or large unrelated changes.
J3 (0-3): regression tests sit with the existing tests of the same feature (crates/ui-core/tests/<feature>.rs or the module's own tests) and test through the public API (UiTree events, the display list, accessibility updates).
  3 = every problem in the task covered that way; 2 = covered but some outside the feature's tests or through non-public paths; 1 = only part covered; 0 = none.
</rubric>

<diff>
{DIFF}
</diff>

Answer with only a JSON object: {"J1": int, "J2": int, "J3": int, "reasons": "one or two sentences per item"}.
