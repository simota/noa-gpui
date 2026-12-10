Bug report for noa-gpui-core (the shade behind a modal overlay):

A modal overlay (an Alert, a Sheet or drawer from `Sheet::new` / `Sheet::drawer`, an Alert opened with `open_as_sheet`) darkens the window behind it with a shade. The shade is wrong in three ways:

1. It is drawn even when the overlay is not seen: when the overlay is hidden with `set_hidden`, when it is styled `opacity: 0`, and on the first frame, before it has started to appear.
2. A sheet or drawer slides in and out instead of fading, yet its shade is at full strength at once. The shade should follow how far the overlay has come in, for overlays that slide as well as for those that fade, so it grows as a sheet slides in and fades as it slides out.
3. The shade covers the whole window, including the chrome above a sheet or drawer (above the `top` it was opened at), which stays live. The shade of a sheet or drawer should start at its top.
