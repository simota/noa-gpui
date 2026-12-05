# Maintenance notes

### Rule: look for the behavior the project already chose before changing it

- Evidence (2026-12-01): three suspected bugs were intended. A test pins that Ctrl+Super
  matches Ctrl shortcuts off Apple platforms; the demo registers Cmd+F on a hidden
  `FindBar` to show it; the furigana demo relies on `TextField::set_text` skipping
  its own text.
- Apply before changing behavior that a reviewer or agent called wrong: search the
  tests, the demo and the docs for the case, and change the docs instead when the code
  is what the project relies on.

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
